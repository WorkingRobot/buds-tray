use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem, SubMenu};
use ksni::{Icon, MenuItem, Status, ToolTip};

use std::sync::Arc;

use crate::core::{Buds, Hub, TOGGLES, gesture_label, op_label};
use crate::icon;
use crate::protocol::{Band, Fit, Gesture, LEFT, RIGHT, Request};

pub struct BudsTray {
    pub hub: Arc<Hub>,
}

impl BudsTray {
    fn send(&self, request: Request) {
        self.hub.send(request);
    }
}

impl ksni::Tray for BudsTray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }

    fn icon_name(&self) -> String {
        if self.hub.lock().battery_levels().is_some() {
            String::new()
        } else {
            "audio-headphones".into()
        }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.hub
            .lock()
            .battery_levels()
            .map(|levels| icon::batteries(&levels))
            .into_iter()
            .collect()
    }

    fn status(&self) -> Status {
        if self.hub.lock().buds.is_some() {
            Status::Active
        } else {
            Status::Passive
        }
    }

    fn title(&self) -> String {
        let core = self.hub.lock();
        core.buds.as_ref().map_or("Buds".into(), |b| b.name.clone())
    }

    fn tool_tip(&self) -> ToolTip {
        let core = self.hub.lock();
        let title = match (&core.buds, core.memory.last()) {
            (Some(buds), _) => buds.name.clone(),
            (None, Some((_, seen))) => format!("{} (disconnected)", seen.name),
            (None, None) => "No buds connected".into(),
        };
        ToolTip {
            title,
            description: core.battery_rows().join("\n"),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let core = self.hub.lock();
        let Some(buds) = &core.buds else {
            let mut menu = vec![label("No buds connected")];
            menu.extend(core.battery_rows().into_iter().map(label));
            menu.push(quit());
            return menu;
        };
        let state = &buds.state;
        let mut menu = vec![label(match buds.model {
            Some(m) if m.name != buds.name => format!("{} ({})", buds.name, m.name),
            _ => buds.name.clone(),
        })];
        menu.extend(core.battery_rows().into_iter().map(label));

        if let Some(anc) = state.anc {
            let options = buds
                .anc_modes()
                .into_iter()
                .map(|m| (m, anc_label(m).into()))
                .collect();
            menu.push(MenuItem::Separator);
            menu.push(submenu(
                &format!("Noise control: {}", anc_label(anc)),
                vec![radio(options, Some(anc), Request::anc)],
            ));
        }
        menu.extend(equalizer(buds));
        if let Some((on, level)) = state.ultra_bass {
            let levels = (1..=5).map(|n| (n * 2, n.to_string())).collect();
            menu.push(submenu(
                "Ultra bass",
                vec![
                    toggle("Enabled", on, move |on| Request::ultra_bass(on, level)),
                    MenuItem::Separator,
                    radio(levels, Some(level), move |level| {
                        Request::ultra_bass(on, level)
                    }),
                ],
            ));
        }
        menu.extend(
            TOGGLES
                .iter()
                .filter_map(|t| Some(toggle(t.label, (t.get)(state)?, t.set))),
        );
        if state.dual_connection == Some(true) && !state.dual_devices.is_empty() {
            menu.push(submenu(
                "Devices",
                state
                    .dual_devices
                    .iter()
                    .map(|d| {
                        let (address, on) = (d.address, d.connected);
                        CheckmarkItem {
                            label: if d.this_host {
                                format!("{} (this device)", d.name)
                            } else {
                                d.name.clone()
                            },
                            checked: on,
                            enabled: !d.this_host,
                            activate: Box::new(move |t: &mut BudsTray| {
                                t.send(Request::connect_device(address, !on))
                            }),
                            ..Default::default()
                        }
                        .into()
                    })
                    .collect(),
            ));
        }
        if !state.gestures.is_empty() {
            menu.push(submenu(
                "Gestures",
                state.gestures.iter().map(|&g| gesture(buds, g)).collect(),
            ));
        }
        menu.push(submenu(
            "Find buds",
            vec![
                action("Ring left", Request::find(LEFT, true)),
                action("Ring right", Request::find(RIGHT, true)),
                action("Stop", Request::find(LEFT, false)),
            ],
        ));
        menu.push(
            StandardItem {
                label: "Ear tip fit test".into(),
                activate: Box::new(|t: &mut BudsTray| {
                    t.hub.fit_test();
                }),
                ..Default::default()
            }
            .into(),
        );
        menu.extend(state.fit.map(|fit| label(fit_label(fit))));
        menu.push(MenuItem::Separator);
        if let Some(firmware) = &state.firmware {
            menu.push(label(format!("Firmware {firmware}")));
        }
        menu.push(quit());
        menu
    }
}

fn equalizer(buds: &Buds) -> Option<MenuItem<BudsTray>> {
    let state = &buds.state;
    let presets = buds.presets();
    let mut items = Vec::new();
    if let Some(preset) = state.eq_preset.filter(|_| !presets.is_empty()) {
        items.push(radio(
            presets.iter().map(|&(v, n)| (v, n.into())).collect(),
            Some(preset),
            Request::eq_preset,
        ));
    }
    if !state.custom_eq.is_empty() {
        if !items.is_empty() {
            items.push(MenuItem::Separator);
        }
        let mut order: Vec<usize> = (0..state.custom_eq.len()).collect();
        order.sort_by_key(|&i| state.custom_eq[i].kind);
        for i in order {
            let band = &state.custom_eq[i];
            let bands = state.custom_eq.clone();
            let gains = (-6..=6).map(|g| (g, format!("{g:+} dB"))).collect();
            let set = move |gain: i8| {
                let mut bands = bands.clone();
                bands[i].gain = f32::from(gain);
                Request::custom_eq(&bands)
            };
            items.push(submenu(
                band_label(band),
                vec![radio(gains, Some(band.gain.round() as i8), set)],
            ));
        }
    }
    (!items.is_empty()).then(|| submenu("Equalizer", items))
}

fn gesture(buds: &Buds, slot: Gesture) -> MenuItem<BudsTray> {
    let options = buds
        .gesture_ops(slot)
        .into_iter()
        .map(|op| (op, op_label(op)))
        .collect();
    submenu(
        &format!(
            "{}: {}",
            bud_label(slot.device),
            gesture_label(slot.gesture)
        ),
        vec![radio(options, Some(slot.op), move |op| {
            Request::gesture(Gesture { op, ..slot })
        })],
    )
}

fn bud_label(device: u8) -> &'static str {
    match device {
        LEFT => "Left",
        RIGHT => "Right",
        _ => "Device",
    }
}

fn anc_label(mode: u8) -> &'static str {
    match mode {
        1 => "ANC high",
        2 => "ANC mid",
        3 => "ANC low",
        4 => "Adaptive ANC",
        5 => "Off",
        7 => "Transparency",
        _ => "Unknown mode",
    }
}

fn band_label(band: &Band) -> &'static str {
    match band.kind {
        0 => "Bass",
        1 => "Mid",
        _ => "Treble",
    }
}

fn fit_label(fit: Fit) -> String {
    let Fit::Result(sides) = fit else {
        return "Fit: testing...".into();
    };
    let [left, right] = sides.map(|s| match s {
        0 => "good",
        1 => "poor",
        _ => "not in ear",
    });
    format!("Fit: left {left}, right {right}")
}

fn label(text: impl Into<String>) -> MenuItem<BudsTray> {
    StandardItem {
        label: text.into(),
        enabled: false,
        ..Default::default()
    }
    .into()
}

fn quit() -> MenuItem<BudsTray> {
    StandardItem {
        label: "Quit".into(),
        activate: Box::new(|_| std::process::exit(0)),
        ..Default::default()
    }
    .into()
}

fn submenu(text: &str, items: Vec<MenuItem<BudsTray>>) -> MenuItem<BudsTray> {
    SubMenu {
        label: text.into(),
        submenu: items,
        ..Default::default()
    }
    .into()
}

fn action(text: &str, request: Request) -> MenuItem<BudsTray> {
    StandardItem {
        label: text.into(),
        activate: Box::new(move |t: &mut BudsTray| t.send(request.clone())),
        ..Default::default()
    }
    .into()
}

fn toggle(
    text: &str,
    on: bool,
    set: impl Fn(bool) -> Request + Send + 'static,
) -> MenuItem<BudsTray> {
    CheckmarkItem {
        label: text.into(),
        checked: on,
        activate: Box::new(move |t: &mut BudsTray| t.send(set(!on))),
        ..Default::default()
    }
    .into()
}

fn radio<V>(
    options: Vec<(V, String)>,
    current: Option<V>,
    set: impl Fn(V) -> Request + Send + 'static,
) -> MenuItem<BudsTray>
where
    V: Copy + PartialEq + Send + 'static,
{
    RadioGroup {
        selected: current
            .and_then(|c| options.iter().position(|(v, _)| *v == c))
            .unwrap_or(usize::MAX),
        options: options
            .iter()
            .map(|(_, l)| RadioItem {
                label: l.clone(),
                ..Default::default()
            })
            .collect(),
        select: Box::new(move |t: &mut BudsTray, i| t.send(set(options[i].0))),
    }
    .into()
}
