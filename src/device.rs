use std::collections::VecDeque;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bluer::rfcomm::{Profile, ProfileHandle, Role, Stream};
use bluer::{Adapter, Device, DeviceEvent, DeviceProperty, Session, Uuid};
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
        if let Some(device) = find_buds(&adapter).await {
            if let Err(e) = session_with(&device, &mut ntapp, &tray, &mut requests).await {
                eprintln!("{}: {e:#}", device.address());
            }
            tray.update(BudsTray::disconnected).await;
        }
        sleep(RETRY).await;
    }
}

async fn session_with(
    device: &Device,
    ntapp: &mut ProfileHandle,
    tray: &Handle<BudsTray>,
    requests: &mut UnboundedReceiver<Request>,
) -> Result<()> {
    let stream = connect(device, ntapp).await?;
    let model = device.name().await?.as_deref().and_then(model::find);
    let name = device.alias().await?;
    eprintln!(
        "connected to {name} ({})",
        model.map_or("unknown model", |m| m.name)
    );
    let address = device.address().to_string();
    tray.update(|t| t.connected(address, name, model)).await;
    while requests.try_recv().is_ok() {}
    tokio::select! {
        result = serve(stream, tray, requests) => result,
        result = disconnected(device) => result,
    }
}

async fn disconnected(device: &Device) -> Result<()> {
    let mut events = device.events().await?;
    while let Some(event) = events.next().await {
        if let DeviceEvent::PropertyChanged(DeviceProperty::Connected(false)) = event {
            bail!("device disconnected");
        }
    }
    bail!("device removed")
}

async fn find_buds(adapter: &Adapter) -> Option<Device> {
    for addr in adapter.device_addresses().await.ok()? {
        let Ok(device) = adapter.device(addr) else {
            continue;
        };
        let is_buds = async {
            Ok::<_, bluer::Error>(
                device.is_connected().await?
                    && device.uuids().await?.is_some_and(|u| u.contains(&NTAPP)),
            )
        };
        if is_buds.await == Ok(true) {
            return Some(device);
        }
    }
    None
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
                queue.extend(frames.iter().filter_map(Request::after));
                tray.update(move |t| frames.iter().for_each(|f| t.apply(f))).await;
            }
            Some(request) = requests.recv() => queue.push_back(request),
            _ = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => in_flight = None,
            _ = refresh.tick() => queue.extend(queries()),
        }
    }
}
