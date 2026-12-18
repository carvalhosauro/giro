use crate::{
    Shared,
    auth::{Auth, Login, Session},
};
use axum::{
    Extension, Json, Router,
    extract::{
        ConnectInfo, DefaultBodyLimit, Path, Query, Request, State, WebSocketUpgrade,
        rejection::JsonRejection,
        ws::{Message, WebSocket},
    },
    http::{
        HeaderMap, HeaderValue, Method, StatusCode,
        header::{CACHE_CONTROL, SET_COOKIE},
    },
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use giro_wire::{env, now_ms};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex, Notify},
    time::interval,
};

#[derive(Clone)]
struct App {
    ward: Shared,
    token: String,
    auth: Arc<Mutex<Auth>>,
    cleaning_ms: u64,
    restart: Option<Arc<Notify>>,
    control: String,
    http: reqwest::Client,
}

type Reply = Result<Json<Value>, StatusCode>;

fn internal(error: impl std::fmt::Display) -> StatusCode {
    eprintln!("Erro interno: {error}");
    StatusCode::INTERNAL_SERVER_ERROR
}

async fn authenticate(State(app): State<App>, mut req: Request, next: Next) -> Response {
    let check_origin = req.method() == Method::POST || req.uri().path() == "/api/ws";
    let session =
        app.auth
            .lock()
            .await
            .authenticate(req.headers(), &app.token, check_origin, Instant::now());
    match session {
        Ok(session) => {
            req.extensions_mut().insert(session);
        }
        Err(status) => return status.into_response(),
    }
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub fn router(
    ward: Shared,
    token: String,
    cleaning_ms: u64,
    restart: Option<Arc<Notify>>,
) -> giro_wire::Result<Router> {
    let app = App {
        ward,
        token,
        auth: Arc::new(Mutex::new(Auth::from_env())),
        cleaning_ms,
        restart,
        control: format!("{}/demo", env("GIRO_CONTROL_URL", "http://127.0.0.1:8090")),
        http: reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()?,
    };
    Ok(Router::new()
        .route("/api/session", get(session))
        .route("/api/logout", post(logout))
        .route("/api/beds", get(beds))
        .route("/api/beds/{bed}/commands", post(command))
        .route("/api/ws", get(websocket))
        .route("/api/events", get(events))
        .route("/api/cleaning", get(cleaning))
        .route("/api/integrity", get(integrity))
        .route("/api/demo", get(demo).post(change_demo))
        .route_layer(middleware::from_fn_with_state(app.clone(), authenticate))
        .route("/api/login", post(login).layer(DefaultBodyLimit::max(1024)))
        .route("/health", get(|| async { Json(json!({"ok":true})) }))
        .with_state(app)
        .merge(crate::web::router()))
}

fn session_info(app: &App, user: &Session) -> Json<Value> {
    Json(json!({"role":user.role, "actor":user.actor, "cleaning_ms":app.cleaning_ms}))
}

async fn login(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    credentials: Result<Json<Login>, JsonRejection>,
) -> Response {
    let Ok(Json(credentials)) = credentials else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"Informe o perfil e a senha."})),
        )
            .into_response();
    };
    match app
        .auth
        .lock()
        .await
        .login(&headers, peer.ip(), &credentials, Instant::now())
    {
        Ok(user) => (
            [
                (SET_COOKIE, user.cookie(false)),
                (CACHE_CONTROL, "no-store".into()),
            ],
            session_info(&app, &user),
        )
            .into_response(),
        Err(status) => {
            let message = match status {
                StatusCode::UNAUTHORIZED => "Perfil ou senha incorretos.",
                StatusCode::TOO_MANY_REQUESTS => "Muitas tentativas. Aguarde um minuto.",
                StatusCode::FORBIDDEN => "Origem não permitida.",
                _ => "Acesso temporariamente indisponível.",
            };
            (status, Json(json!({"error":message}))).into_response()
        }
    }
}

async fn session(State(app): State<App>, Extension(user): Extension<Session>) -> Json<Value> {
    session_info(&app, &user)
}

async fn logout(State(app): State<App>, Extension(user): Extension<Session>) -> Response {
    app.auth.lock().await.logout(&user);
    (StatusCode::NO_CONTENT, [(SET_COOKIE, user.cookie(true))]).into_response()
}

async fn beds(State(app): State<App>) -> Json<Vec<Value>> {
    Json(app.ward.lock().await.snapshots())
}

#[derive(Deserialize)]
struct Command {
    action: String,
}

async fn command(
    State(app): State<App>,
    Extension(user): Extension<Session>,
    Path(name): Path<String>,
    Json(request): Json<Command>,
) -> Reply {
    if !user.can_operate() {
        return Err(StatusCode::FORBIDDEN);
    }
    let result = app
        .ward
        .lock()
        .await
        .command_as(&name, now_ms(), &request.action, &user.actor)
        .map_err(internal)?;
    result.map(Json).ok_or(StatusCode::CONFLICT)
}

#[derive(Deserialize)]
struct Filter {
    bed: Option<String>,
    staff: Option<u32>,
    limit: Option<usize>,
}

async fn events(State(app): State<App>, Query(filter): Query<Filter>) -> Reply {
    let logs = app
        .ward
        .lock()
        .await
        .store
        .history(filter.bed.as_deref(), filter.limit.unwrap_or(100).min(1000))
        .map_err(internal)?;
    Ok(Json(json!(logs)))
}

async fn cleaning(State(app): State<App>, Query(filter): Query<Filter>) -> Reply {
    let cleanings = app
        .ward
        .lock()
        .await
        .store
        .cleaning(
            filter.bed.as_deref(),
            filter.staff,
            filter.limit.unwrap_or(100).min(1000),
        )
        .map_err(internal)?;
    Ok(Json(json!(cleanings)))
}

async fn integrity(State(app): State<App>) -> Reply {
    let count = app.ward.lock().await.store.verify().map_err(internal)?;
    Ok(Json(json!({"ok":true,"count":count})))
}

async fn demo(State(app): State<App>, Extension(user): Extension<Session>) -> Reply {
    if !user.can_demo(None) {
        return Err(StatusCode::FORBIDDEN);
    }
    control(&app, None, &user.actor).await
}

async fn change_demo(
    State(app): State<App>,
    Extension(user): Extension<Session>,
    Json(action): Json<Value>,
) -> Result<Response, StatusCode> {
    if !user.can_demo(action["action"].as_str()) {
        return Err(StatusCode::FORBIDDEN);
    }
    if action["action"] == "restart_server" {
        let restart = app.restart.as_ref().ok_or(StatusCode::FORBIDDEN)?;
        let data = json!({"ok":true});
        app.ward
            .lock()
            .await
            .demo_as(
                now_ms(),
                json!({"action":"restart_server"}),
                &data,
                &user.actor,
            )
            .map_err(internal)?;
        // Graceful shutdown drains this response before the process exits.
        restart.notify_one();
        return Ok((StatusCode::ACCEPTED, Json(data)).into_response());
    }
    Ok(control(&app, Some(action), &user.actor)
        .await?
        .into_response())
}

async fn control(app: &App, action: Option<Value>, actor: &str) -> Reply {
    let req = if let Some(cmd) = &action {
        app.http.post(&app.control).json(cmd)
    } else {
        app.http.get(&app.control)
    };
    let response = req
        .bearer_auth(&app.token)
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !response.status().is_success() {
        return Err(response.status());
    }
    let data = response.json::<Value>().await.map_err(internal)?;
    if let Some(cmd) = action {
        app.ward
            .lock()
            .await
            .demo_as(now_ms(), cmd, &data, actor)
            .map_err(internal)?;
    }
    Ok(Json(data))
}

async fn websocket(
    State(app): State<App>,
    Extension(user): Extension<Session>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade.on_upgrade(move |socket| stream(socket, app, user))
}

async fn stream(mut socket: WebSocket, app: App, user: Session) {
    let mut timer = interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            _=timer.tick()=> {
                if !app.auth.lock().await.active(&user, Instant::now()) {
                    let _ = socket.send(Message::Close(None)).await;
                    return;
                }
                let snapshots=app.ward.lock().await.snapshots();
                let Ok(text)=serde_json::to_string(&snapshots) else {return};
                if socket.send(Message::Text(text.into())).await.is_err(){return;}
            }
            msg=socket.recv()=>if !matches!(msg, Some(Ok(Message::Ping(_) | Message::Pong(_)))) {return;}
        }
    }
}
