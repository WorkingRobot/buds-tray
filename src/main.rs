mod device;
mod icon;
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
    }
    .spawn()
    .await?;
    device::run(tray, rx).await
}
