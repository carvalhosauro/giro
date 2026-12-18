//! Real-time sensor simulation and authenticated demo control.
#[path = "../live/mod.rs"]
mod live;

#[tokio::main]
async fn main() -> giro_wire::Result<()> {
    live::run().await
}
