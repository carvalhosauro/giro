mod control;
mod node;
mod outbox;
mod proxy;

use giro_wire::{Result, beds, env, token};
use node::{Bed, Node};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::Mutex,
    time::{MissedTickBehavior, interval},
};

const BASE_PORT: u16 = 18_880;

pub(super) async fn run() -> Result<()> {
    let bind = env("GIRO_BIND", "127.0.0.1");
    let broker = env("GIRO_BROKER", "localhost:8883");
    let data = PathBuf::from(env("GIRO_DATA", ".giro/sim"));
    let count = beds()?;
    let token = token()?;
    std::fs::create_dir_all(&data)?;
    let listener = TcpListener::bind((bind.as_str(), 8090)).await?;
    let links = proxy::start(&bind, BASE_PORT, &broker, count).await?;
    let mut fleet = BTreeMap::new();
    for index in 1..=count {
        let id = format!("bed-{index:02}");
        let node = Node::new(index, &data.join(format!("{id}.sqlite3")))?;
        let bed = Arc::new(Mutex::new(node));
        bed.lock().await.restart(&bed)?;
        tokio::spawn(sample_bed(id.clone(), bed.clone()));
        fleet.insert(id, bed);
    }
    let router = control::router(fleet, links, token);
    eprintln!("giro-live: {count} beds on {}", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}

async fn sample_bed(id: String, bed: Bed) {
    let mut timer = interval(Duration::from_millis(100));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        if let Err(error) = bed.lock().await.tick(Instant::now()) {
            eprintln!("{id}: sampling failed: {error}");
        }
    }
}
