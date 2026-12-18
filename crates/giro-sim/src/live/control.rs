//! The control plane exposes the simulated inputs, never an alternate telemetry feed.
use super::{node::Bed, proxy::Proxies};
use axum::{
    Json, Router,
    extract::{Request, State, rejection::JsonRejection},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use giro_sim::scenario::{FaultKind, Pose, Target};
use giro_wire::{Result, authorized, now_ms};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};
use tokio::sync::Mutex;

struct Control {
    beds: BTreeMap<String, Bed>,
    links: Proxies,
    internet: bool,
}

type Shared = Arc<Mutex<Control>>;
type Reply = (StatusCode, Json<Value>);

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Pose {
        bed: String,
        pose: Pose,
    },
    Nurse {
        bed: String,
        enabled: bool,
    },
    Fault {
        bed: String,
        target: Target,
        kind: Option<FaultKind>,
    },
    Badge {
        bed: String,
        badge_id: u32,
    },
    Reboot {
        bed: String,
    },
    Replay {
        bed: String,
    },
    Forge {
        bed: String,
    },
    Link {
        link: String,
        enabled: bool,
    },
    Reset,
}

fn ok() -> Reply {
    (StatusCode::OK, Json(json!({"ok":true})))
}

fn error(code: StatusCode, message: &str) -> Reply {
    (code, Json(json!({"error":message})))
}

fn internal(failure: &dyn std::error::Error) -> Reply {
    eprintln!("Demo action failed: {failure}");
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Falha interna no simulador",
    )
}

async fn authenticate(State(token): State<String>, req: Request, next: Next) -> Response {
    if authorized(req.headers(), &token) {
        next.run(req).await
    } else {
        error(StatusCode::UNAUTHORIZED, "Credencial inválida").into_response()
    }
}

pub(super) fn router(beds: BTreeMap<String, Bed>, links: Proxies, token: String) -> Router {
    let shared = Arc::new(Mutex::new(Control {
        beds,
        links,
        internet: true,
    }));
    Router::new()
        .route("/demo", get(read).post(write))
        .route_layer(middleware::from_fn_with_state(token, authenticate))
        .with_state(shared)
}

async fn read(State(shared): State<Shared>) -> Reply {
    let state = shared.lock().await;
    let mut links = json!({"internet":state.internet, "server":state.links.enabled("server"), "broker":state.links.enabled("broker")});
    let mut beds = Vec::new();
    for (id, bed) in &state.beds {
        let enabled = state.links.enabled(id);
        links[id] = json!(enabled);
        match bed.lock().await.snapshot(enabled) {
            Ok(snapshot) => beds.push(snapshot),
            Err(e) => return internal(e.as_ref()),
        }
    }
    (StatusCode::OK, Json(json!({"beds":beds,"links":links})))
}

async fn write(
    State(shared): State<Shared>,
    action: std::result::Result<Json<Action>, JsonRejection>,
) -> Reply {
    let Ok(Json(action)) = action else {
        return error(StatusCode::BAD_REQUEST, "Ação inválida");
    };
    shared
        .lock()
        .await
        .apply(action)
        .await
        .unwrap_or_else(|e| internal(e.as_ref()))
}

impl Control {
    async fn reset(&mut self) -> Result<Reply> {
        let mut sequences = BTreeMap::new();
        for (id, bed) in &self.beds {
            let seq = bed.lock().await.reset(bed)?;
            sequences.insert(id, seq);
            let _ = self.links.set(id, true);
        }
        let _ = self.links.set("server", true);
        let _ = self.links.set("broker", true);
        self.internet = true;
        Ok((
            StatusCode::OK,
            Json(json!({"ok":true,"sequences":sequences})),
        ))
    }

    async fn apply(&mut self, action: Action) -> Result<Reply> {
        let id = match &action {
            Action::Reset => return self.reset().await,
            Action::Link { link, enabled } => {
                if link == "internet" {
                    // Only the external access indicator changes. All local links remain active.
                    self.internet = *enabled;
                } else if !self.links.set(link, *enabled) {
                    return Ok(error(StatusCode::NOT_FOUND, "Conexão desconhecida"));
                }
                return Ok(ok());
            }
            Action::Pose { bed, .. }
            | Action::Nurse { bed, .. }
            | Action::Fault { bed, .. }
            | Action::Badge { bed, .. }
            | Action::Reboot { bed }
            | Action::Forge { bed }
            | Action::Replay { bed } => bed,
        };
        let Some(bed) = self.beds.get(id) else {
            return Ok(error(StatusCode::NOT_FOUND, "Leito desconhecido"));
        };
        let mut node = bed.lock().await;
        match action {
            Action::Pose { pose, .. } => {
                let since = node.set_pose(pose, now_ms());
                return Ok((StatusCode::OK, Json(json!({"ok":true,"pose_since":since}))));
            }
            Action::Nurse { enabled, .. } => node.set_nurse(enabled, now_ms()),
            Action::Fault {
                target: Target::Radar,
                kind: Some(FaultKind::OutOfRange),
                ..
            } => {
                return Ok(error(
                    StatusCode::BAD_REQUEST,
                    "O radar não possui faixa de pressão",
                ));
            }
            Action::Fault { target, kind, .. } => node.fault(target, kind),
            Action::Badge { badge_id, .. } => {
                let enabled = self.links.enabled(id) && self.links.enabled("server");
                let seq = node.badge(badge_id, enabled)?;
                return Ok((StatusCode::OK, Json(json!({"ok":true,"seq":seq}))));
            }
            Action::Reboot { .. } => node.restart(bed)?,
            Action::Forge { .. } => {
                if self.links.enabled(id)
                    && let Some(target) = node.forge()?
                {
                    return Ok((
                        StatusCode::OK,
                        Json(json!({"ok":true, "target_bed":target})),
                    ));
                }
                return Ok(error(
                    StatusCode::CONFLICT,
                    "Conecte o leito para testar a ACL",
                ));
            }
            Action::Replay { .. } => {
                if !self.links.enabled(id) || !node.replay()? {
                    return Ok(error(
                        StatusCode::CONFLICT,
                        "Conecte o leito e aguarde um evento confirmado",
                    ));
                }
            }
            Action::Link { .. } | Action::Reset => unreachable!(),
        }
        Ok(ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_valid_actions_and_fields() {
        for obj in [
            json!({"action":"pose","bed":"bed-01","pose":"lying_center"}),
            json!({"action":"nurse","bed":"bed-01","enabled":true}),
            json!({"action":"badge","bed":"bed-01","badge_id":7}),
            json!({"action":"forge","bed":"bed-01"}),
            json!({"action":"replay","bed":"bed-01"}),
            json!({"action":"fault","bed":"bed-01","target":"radar","kind":null}),
            json!({"action":"link","link":"broker","enabled":false}),
            json!({"action":"reset"}),
        ] {
            assert!(serde_json::from_value::<Action>(obj).is_ok());
        }
        for obj in [
            json!({"action":"pose","bed":"bed-01","pose":"flying"}),
            json!({"action":"fault","bed":"bed-01","target":"z","kind":"stuck"}),
            json!({"action":"badge","bed":"bed-01","badge_id":-1}),
            json!({"action":"forge","bed":"bed-01","target_bed":"bed-03"}),
            json!({"action":"link","link":"broker","enabled":true,"extra":9}),
        ] {
            assert!(serde_json::from_value::<Action>(obj).is_err());
        }
    }
}
