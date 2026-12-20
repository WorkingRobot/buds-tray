mod device;
mod icon;
mod memory;
mod model;
mod protocol;
mod tray;

use ksni::TrayMethods;
use tokio::sync::mpsc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let (requests, rx) = mpsc::unbounded_channel();
    let tray = tray::BudsTray {
        requests,
        buds: None,
        memory: memory::load(),
    }
    .spawn()
    .await?;
    device::run(tray, rx).await
}
