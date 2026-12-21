use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use zbus::fdo;
use zbus::names::InterfaceName;
use zbus::object_server::Interface;
use zbus::{Variant, connection, interface};

use crate::core::{Hub, TOGGLES, gesture_label, op_label};
use crate::protocol::{Fit, Gesture, LEFT, Level, RIGHT, Request, State};

const NAME: &str = "dev.camora.BudsTray";
const PATH: &str = "/dev/camora/BudsTray";
const INTERFACE: &str = "dev.camora.BudsTray1";

const ANC: [(u8, &str); 6] = [
    (1, "high"),
    (2, "mid"),
    (3, "low"),
    (4, "adaptive"),
    (5, "off"),
    (7, "transparency"),
];

type GestureRow = (u8, u8, u8, u8, String, Vec<(u8, String)>);

struct Service(Arc<Hub>);

impl Service {
    fn bud_state(&self, id: u8) -> String {
        let core = self.0.lock();
        core.buds
            .as_ref()
            .map_or("", |b| b.state.bud_state(id))
            .into()
    }

    fn per_bud(&self, field: impl Fn(&State) -> &[Option<String>; 2]) -> HashMap<String, String> {
        let core = self.0.lock();
        let Some(buds) = &core.buds else {
            return HashMap::new();
        };
        ["left", "right"]
            .into_iter()
            .zip(field(&buds.state))
            .filter_map(|(bud, value)| Some((bud.into(), value.clone()?)))
            .collect()
    }

    fn level(&self, i: usize) -> Option<(Level, bool)> {
        self.0.lock().levels()[i]
    }
}

#[interface(name = "dev.camora.BudsTray1")]
impl Service {
    #[zbus(property)]
    fn connected(&self) -> bool {
        self.0.lock().buds.is_some()
    }

    #[zbus(property)]
    fn name(&self) -> String {
        let core = self.0.lock();
        match (&core.buds, core.memory.last()) {
            (Some(buds), _) => buds.name.clone(),
            (None, Some((_, seen))) => seen.name.clone(),
            (None, None) => String::new(),
        }
    }

    #[zbus(property)]
    fn address(&self) -> String {
        let core = self.0.lock();
        core.buds
            .as_ref()
            .map_or(String::new(), |b| b.address.clone())
    }

    #[zbus(property)]
    fn model(&self) -> String {
        let core = self.0.lock();
        core.buds
            .as_ref()
            .and_then(|b| b.model)
            .map_or(String::new(), |m| m.name.into())
    }

    #[zbus(property)]
    fn left_state(&self) -> String {
        self.bud_state(LEFT)
    }

    #[zbus(property)]
    fn right_state(&self) -> String {
        self.bud_state(RIGHT)
    }

    #[zbus(property)]
    fn model_id(&self) -> String {
        let core = self.0.lock();
        let id = core.buds.as_ref().and_then(|b| b.state.model_id);
        id.map_or(String::new(), |id| format!("{id:04X}"))
    }

    #[zbus(property)]
    fn bud_firmware(&self) -> HashMap<String, String> {
        self.per_bud(|s| &s.bud_firmware)
    }

    #[zbus(property)]
    fn serials(&self) -> HashMap<String, String> {
        self.per_bud(|s| &s.serials)
    }

    #[zbus(property)]
    fn left(&self) -> i32 {
        self.level(0).map_or(-1, |(l, _)| l.percent.into())
    }

    #[zbus(property)]
    fn right(&self) -> i32 {
        self.level(1).map_or(-1, |(l, _)| l.percent.into())
    }

    #[zbus(property)]
    fn case(&self) -> i32 {
        self.level(2).map_or(-1, |(l, _)| l.percent.into())
    }

    #[zbus(property)]
    fn left_charging(&self) -> bool {
        self.level(0).is_some_and(|(l, _)| l.charging)
    }

    #[zbus(property)]
    fn right_charging(&self) -> bool {
        self.level(1).is_some_and(|(l, _)| l.charging)
    }

    #[zbus(property)]
    fn case_charging(&self) -> bool {
        self.level(2).is_some_and(|(l, _)| l.charging)
    }

    #[zbus(property)]
    fn left_last_seen(&self) -> bool {
        self.level(0).is_some_and(|(_, live)| !live)
    }

    #[zbus(property)]
    fn right_last_seen(&self) -> bool {
        self.level(1).is_some_and(|(_, live)| !live)
    }

    #[zbus(property)]
    fn case_last_seen(&self) -> bool {
        self.level(2).is_some_and(|(_, live)| !live)
    }

    #[zbus(property)]
    fn anc(&self) -> String {
        let core = self.0.lock();
        let mode = core.buds.as_ref().and_then(|b| b.state.anc);
        ANC.iter()
            .find(|&&(m, _)| Some(m) == mode)
            .map_or(String::new(), |&(_, n)| n.into())
    }

    #[zbus(property)]
    fn anc_modes(&self) -> Vec<String> {
        let core = self.0.lock();
        let modes = core.buds.as_ref().map_or(vec![], |b| b.anc_modes());
        ANC.iter()
            .filter(|(m, _)| modes.contains(m))
            .map(|&(_, n)| n.into())
            .collect()
    }

    #[zbus(property)]
    fn eq_preset(&self) -> String {
        let core = self.0.lock();
        let Some(buds) = &core.buds else {
            return String::new();
        };
        buds.presets()
            .iter()
            .find(|&&(v, _)| Some(v) == buds.state.eq_preset)
            .map_or(String::new(), |&(_, n)| n.into())
    }

    #[zbus(property)]
    fn eq_presets(&self) -> Vec<String> {
        let core = self.0.lock();
        core.buds.as_ref().map_or(vec![], |b| {
            b.presets().iter().map(|&(_, n)| n.into()).collect()
        })
    }

    #[zbus(property)]
    fn custom_eq(&self) -> Vec<(u32, f64)> {
        let core = self.0.lock();
        let mut bands: Vec<_> = core.buds.iter().flat_map(|b| &b.state.custom_eq).collect();
        bands.sort_by_key(|b| b.kind);
        bands
            .iter()
            .map(|b| (b.kind.into(), b.gain.into()))
            .collect()
    }

    /// Whether the buds report ultra bass, whether it is on, and its level (2 to 10).
    #[zbus(property)]
    fn ultra_bass(&self) -> (bool, bool, u8) {
        let core = self.0.lock();
        let ultra = core.buds.as_ref().and_then(|b| b.state.ultra_bass);
        ultra.map_or((false, false, 0), |(on, level)| (true, on, level))
    }

    /// Per gesture: bud, button, kind, current action, label, and the allowed (action, label) pairs.
    #[zbus(property)]
    fn gestures(&self) -> Vec<GestureRow> {
        let core = self.0.lock();
        let Some(buds) = &core.buds else {
            return vec![];
        };
        buds.state
            .gestures
            .iter()
            .map(|&g| {
                let ops = buds.gesture_ops(g).into_iter().map(|op| (op, op_label(op)));
                (
                    g.device,
                    g.button,
                    g.gesture,
                    g.op,
                    gesture_label(g.gesture),
                    ops.collect(),
                )
            })
            .collect()
    }

    #[zbus(property)]
    fn toggles(&self) -> HashMap<String, bool> {
        let core = self.0.lock();
        let Some(buds) = &core.buds else {
            return HashMap::new();
        };
        TOGGLES
            .iter()
            .filter_map(|t| Some((t.key.into(), (t.get)(&buds.state)?)))
            .collect()
    }

    #[zbus(property)]
    fn devices(&self) -> Vec<(String, bool, bool, String)> {
        let core = self.0.lock();
        let Some(buds) = &core.buds else {
            return vec![];
        };
        buds.state
            .dual_devices
            .iter()
            .map(|d| {
                let address = d.address.iter().map(|b| format!("{b:02x}")).collect();
                (d.name.clone(), d.connected, d.this_host, address)
            })
            .collect()
    }

    #[zbus(property)]
    fn fit(&self) -> String {
        let core = self.0.lock();
        let fit = core.buds.as_ref().and_then(|b| b.state.fit);
        match fit {
            None => String::new(),
            Some(Fit::Testing) => "testing".into(),
            Some(Fit::Result(sides)) => sides
                .map(|s| {
                    ["good", "poor", "out"]
                        .get(usize::from(s))
                        .copied()
                        .unwrap_or("out")
                })
                .join(","),
        }
    }

    #[zbus(property)]
    fn firmware(&self) -> String {
        let core = self.0.lock();
        core.buds
            .as_ref()
            .and_then(|b| b.state.firmware.clone())
            .unwrap_or_default()
    }

    fn set_anc(&self, mode: &str) -> fdo::Result<()> {
        let (mode, _) = ANC
            .iter()
            .find(|&&(_, n)| n == mode)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown mode {mode}")))?;
        self.0.send(Request::anc(*mode));
        Ok(())
    }

    fn set_eq_preset(&self, preset: &str) -> fdo::Result<()> {
        let core = self.0.lock();
        let id = core
            .buds
            .as_ref()
            .and_then(|b| b.presets().iter().find(|&&(_, n)| n == preset))
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown preset {preset}")))?
            .0;
        self.0.send(Request::eq_preset(id));
        Ok(())
    }

    fn set_custom_eq_gain(&self, kind: u32, gain: f64) -> fdo::Result<()> {
        let core = self.0.lock();
        let mut bands = core
            .buds
            .as_ref()
            .map_or(vec![], |b| b.state.custom_eq.clone());
        let band = bands
            .iter_mut()
            .find(|b| u32::from(b.kind) == kind)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown band {kind}")))?;
        band.gain = gain.clamp(-6.0, 6.0) as f32;
        self.0.send(Request::custom_eq(&bands));
        Ok(())
    }

    fn set_ultra_bass(&self, on: bool, level: u8) -> fdo::Result<()> {
        if !(2..=10).contains(&level) {
            return Err(fdo::Error::InvalidArgs(format!("unknown level {level}")));
        }
        self.0.send(Request::ultra_bass(on, level));
        Ok(())
    }

    fn set_gesture(&self, device: u8, kind: u8, action: u8) -> fdo::Result<()> {
        let core = self.0.lock();
        let buds = core.buds.as_ref();
        let slot = buds
            .and_then(|b| {
                b.state
                    .gestures
                    .iter()
                    .find(|g| g.device == device && g.gesture == kind)
            })
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown gesture {device}/{kind}")))?;
        if !buds.is_some_and(|b| b.gesture_ops(*slot).contains(&action)) {
            return Err(fdo::Error::InvalidArgs(format!("unknown action {action}")));
        }
        self.0.send(Request::gesture(Gesture {
            op: action,
            ..*slot
        }));
        Ok(())
    }

    fn set_toggle(&self, key: &str, on: bool) -> fdo::Result<()> {
        let toggle = TOGGLES
            .iter()
            .find(|t| t.key == key)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown toggle {key}")))?;
        self.0.send((toggle.set)(on));
        Ok(())
    }

    fn connect_device(&self, address: &str, on: bool) -> fdo::Result<()> {
        let core = self.0.lock();
        let device = core
            .buds
            .iter()
            .flat_map(|b| &b.state.dual_devices)
            .find(|d| {
                d.address
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
                    == address
            })
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown device {address}")))?;
        self.0.send(Request::connect_device(device.address, on));
        Ok(())
    }

    fn test_fit(&self) {
        self.0.fit_test();
    }

    fn find(&self, bud: &str, ring: bool) -> fdo::Result<()> {
        let bud = match bud {
            "left" => LEFT,
            "right" => RIGHT,
            _ => return Err(fdo::Error::InvalidArgs(format!("unknown bud {bud}"))),
        };
        self.0.send(Request::find(bud, ring));
        Ok(())
    }
}

pub async fn serve(hub: Arc<Hub>) -> zbus::Result<()> {
    let mut changed = hub.subscribe();
    let connection = connection::Builder::session()
        .name(NAME)
        .serve_at(PATH, Service(hub))
        .build()
        .await?;
    let iface = connection
        .object_server()
        .interface::<_, Service>(PATH)
        .await?;
    let mut last = HashMap::new();
    while changed.changed().await.is_ok() {
        let emitter = iface.signal_emitter();
        let all = iface
            .get()
            .await
            .get_all(connection.object_server(), &connection, None, emitter)
            .await?;
        let diff: HashMap<_, _> = all
            .iter()
            .filter(|(k, v)| last.get(*k) != Some(*v))
            .map(|(k, v)| (k.as_str(), Variant::from(v.clone())))
            .collect();
        if !diff.is_empty() {
            fdo::Properties::properties_changed(
                emitter,
                InterfaceName::from_static_str_unchecked(INTERFACE),
                diff,
                Cow::Borrowed(&[]),
            )
            .await?;
        }
        last = all;
    }
    Ok(())
}
