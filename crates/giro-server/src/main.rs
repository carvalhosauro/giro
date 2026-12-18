//! Local ward server. The API and MQTT consumer share a single event writer.
mod api;
mod auth;
mod store;
mod ward;
mod web;

use giro_state::StateConfig;
use giro_wire::{Result, beds, connect, env, now_ms, token, topic};
use rumqttc::{AsyncClient, Event, EventLoop, Incoming, QoS};
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    sync::{Mutex, Notify, oneshot},
    time::{interval, sleep, timeout},
};
use ward::Ward;

type Shared = Arc<Mutex<Ward>>;

async fn mqtt(ward: Shared, client: AsyncClient, mut events: EventLoop) {
    loop {
        match events.poll().await {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                for kind in ["status", "occupancy", "badge", "telemetry"] {
                    if let Err(error) = client.try_subscribe(topic("+", kind), QoS::AtLeastOnce) {
                        eprintln!("Erro ao assinar {kind}: {error}");
                    }
                }
            }
            Ok(Event::Incoming(Incoming::Publish(message))) => {
                let Some((name, kind)) = message
                    .topic
                    .strip_prefix("giro/v1/uti/")
                    .and_then(|s| s.split_once('/'))
                else {
                    continue;
                };
                let ack = ward
                    .lock()
                    .await
                    .ingest(name, kind, &message.payload, now_ms());
                match ack {
                    Ok(Some(seq)) => {
                        let payload = format!("{{\"ack\":{seq}}}");
                        if let Err(error) =
                            client.try_publish(topic(name, "cmd"), QoS::AtLeastOnce, false, payload)
                        {
                            eprintln!("ACK pendente para {name}: {error}");
                        }
                    }
                    Ok(None) => {}
                    Err(error) => eprintln!("Falha ao processar {name}/{kind}: {error}"),
                }
            }
            Err(error) => {
                ward.lock().await.disconnect();
                eprintln!("Reconectando ao broker: {error}");
                sleep(Duration::from_secs(1)).await;
            }
            _ => {}
        }
    }
}

async fn clock(ward: Shared) {
    let mut timer = interval(Duration::from_secs(1));
    loop {
        timer.tick().await;
        if let Err(error) = ward.lock().await.tick(now_ms()) {
            eprintln!("Falha na atualização dos leitos: {error}");
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let token = token()?;
    let config = StateConfig {
        t_min_cleaning_ms: env("GIRO_CLEANING_MS", "1200000").parse()?,
        ..StateConfig::default()
    };
    let data = PathBuf::from(env("GIRO_DATA", ".giro/server-data"));
    std::fs::create_dir_all(&data)?;
    let store = store::Store::open(&data.join("events.sqlite3"))?;
    let ward = Arc::new(Mutex::new(Ward::new(store, beds()?, config, now_ms())?));
    let (client, events) = connect("server", &env("GIRO_PROXY_HOST", "localhost"), 18880)?;
    let shutdown = Arc::new(Notify::new());
    let restart = (env("GIRO_ALLOW_RESTART", "0") == "1").then(|| shutdown.clone());
    let api = api::router(ward.clone(), token, config.t_min_cleaning_ms, restart)?;
    let port: u16 = env("GIRO_HTTP_PORT", "8080").parse()?;
    let listener = TcpListener::bind((env("GIRO_BIND", "127.0.0.1").as_str(), port)).await?;
    eprintln!("giro-server: {}", listener.local_addr()?);
    tokio::spawn(mqtt(ward.clone(), client, events));
    tokio::spawn(clock(ward));
    let (stop, stopped) = oneshot::channel::<()>();
    let server = axum::serve(
        listener,
        api.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = stopped.await;
    })
    .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => result?,
        () = shutdown.notified() => {
            let _ = stop.send(());
            // Give the restart request time to flush, even with slow peers.
            if let Ok(result) = timeout(Duration::from_secs(3), server).await {
                result?;
            }
        }
    }
    Ok(())
}
