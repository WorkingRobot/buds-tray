mod core;
mod dbus;
mod device;
mod icon;
mod memory;
mod model;
mod protocol;
mod tray;

use std::env;
use std::sync::Arc;

use ksni::TrayMethods;
use tokio::sync::mpsc;

use crate::core::Hub;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let (requests, rx) = mpsc::unbounded_channel();
    let hub = Arc::new(Hub::new(requests));
    if !env::args().any(|a| a == "--no-tray") {
        let tray = tray::BudsTray { hub: hub.clone() }.spawn().await?;
        let mut changed = hub.subscribe();
        tokio::spawn(async move {
            while changed.changed().await.is_ok() {
                tray.update(|_| {}).await;
            }
        });
    }
    tokio::select! {
        result = device::run(&hub, rx) => result,
        result = dbus::serve(hub.clone()) => Ok(result?),
    }
}
