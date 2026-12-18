use std::collections::VecDeque;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bluer::rfcomm::{Profile, ProfileHandle, Role, Stream};
use bluer::{Adapter, Device, Session, Uuid};
use futures_util::StreamExt;
use ksni::Handle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, interval_at, sleep, sleep_until, timeout};

use crate::model;
use crate::protocol::{Decoder, Request, encode, queries};
use crate::tray::BudsTray;

const NTAPP: Uuid = Uuid::from_u128(0xaeac4a03_dff5_498f_843a_34487cf133eb);
const REPLY_TIMEOUT: Duration = Duration::from_secs(1);
const REFRESH: Duration = Duration::from_secs(60);
const RETRY: Duration = Duration::from_secs(3);

pub async fn run(tray: Handle<BudsTray>, mut requests: UnboundedReceiver<Request>) -> Result<()> {
    let session = Session::new().await?;
    let adapter = session.default_adapter().await?;
    let mut ntapp = session
        .register_profile(Profile {
            uuid: NTAPP,
            role: Some(Role::Client),
            require_authentication: Some(false),
            require_authorization: Some(false),
            auto_connect: Some(false),
            ..Default::default()
        })
        .await?;
    loop {
        if let Some(device) = find_buds(&adapter).await? {
            match connect(&device, &mut ntapp).await {
                Ok(stream) => {
                    let model = device.name().await?.as_deref().and_then(model::find);
                    let name = device.alias().await?;
                    eprintln!(
                        "connected to {name} ({})",
                        model.map_or("unknown model", |m| m.name)
                    );
                    tray.update(|t| t.connected(name, model)).await;
                    while requests.try_recv().is_ok() {}
                    if let Err(e) = serve(stream, &tray, &mut requests).await {
                        eprintln!("{}: {e:#}", device.address());
                    }
                    tray.update(BudsTray::disconnected).await;
                }
                Err(e) => eprintln!("{}: {e:#}", device.address()),
            }
        }
        sleep(RETRY).await;
    }
}

async fn find_buds(adapter: &Adapter) -> Result<Option<Device>> {
    for addr in adapter.device_addresses().await? {
        let device = adapter.device(addr)?;
        if device.is_connected().await? && device.uuids().await?.is_some_and(|u| u.contains(&NTAPP))
        {
            return Ok(Some(device));
        }
    }
    Ok(None)
}

/// BlueZ finds the channel through SDP and hands the socket to `profile`; `connect_profile`
/// only returns once that request is accepted, so both are polled together.
async fn connect(device: &Device, profile: &mut ProfileHandle) -> Result<Stream> {
    let connecting = device.connect_profile(&NTAPP);
    tokio::pin!(connecting);
    let request = timeout(Duration::from_secs(10), async {
        tokio::select! {
            request = profile.next() => request.context("profile unregistered"),
            result = &mut connecting => {
                result?;
                bail!("connected without a socket")
            }
        }
    })
    .await
    .context("profile connect timed out")??;
    let stream = request.accept()?;
    connecting.await?;
    Ok(stream)
}

async fn serve(
    mut stream: Stream,
    tray: &Handle<BudsTray>,
    requests: &mut UnboundedReceiver<Request>,
) -> Result<()> {
    let mut queue: VecDeque<Request> = queries().collect();
    let mut decoder = Decoder::default();
    let mut buf = [0; 1024];
    let mut seq = 0u8;
    let mut in_flight: Option<(u8, Instant)> = None;
    let mut refresh = interval_at(Instant::now() + REFRESH, REFRESH);
    loop {
        if in_flight.is_none()
            && let Some(request) = queue.pop_front()
        {
            seq = seq % 253 + 1;
            stream
                .write_all(&encode(request.cmd, seq, &request.payload))
                .await?;
            in_flight = Some((seq, Instant::now() + REPLY_TIMEOUT));
            if let Some(readback) = request.readback() {
                queue.push_front(readback);
            }
        }
        let deadline = in_flight.map(|(_, d)| d);
        tokio::select! {
            n = stream.read(&mut buf) => {
                let n = n?;
                if n == 0 {
                    bail!("connection closed");
                }
                decoder.push(&buf[..n]);
                let frames: Vec<_> = decoder.by_ref().collect();
                if frames.iter().any(|f| in_flight.is_some_and(|(s, _)| s == f.seq)) {
                    in_flight = None;
                }
                tray.update(move |t| frames.iter().for_each(|f| t.apply(f))).await;
            }
            Some(request) = requests.recv() => queue.push_back(request),
            _ = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => in_flight = None,
            _ = refresh.tick() => queue.extend(queries()),
        }
    }
}
