use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem, SubMenu};
use ksni::{Icon, MenuItem, Status, ToolTip};
use tokio::sync::mpsc::UnboundedSender;

use crate::icon;
use crate::model::{ANC_MODES, Model};
use crate::protocol::{Band, Frame, Gesture, LEFT, Level, RIGHT, Request, State};

pub struct BudsTray {
    pub requests: UnboundedSender<Request>,
    pub buds: Option<Buds>,
}

pub struct Buds {
    name: String,
    model: Option<&'static Model>,
    state: State,
}

impl BudsTray {
    pub fn connected(&mut self, name: String, model: Option<&'static Model>) {
        self.buds = Some(Buds {
            name,
            model,
            state: State::default(),
        });
    }

    pub fn disconnected(&mut self) {
        self.buds = None;
    }

    pub fn apply(&mut self, frame: &Frame) {
        if let Some(buds) = &mut self.buds {
            buds.state.apply(frame);
        }
    }

    /// Left and right, plus the case once it has reported; `None` until either bud has.
    fn battery_levels(&self) -> Option<Vec<Option<Level>>> {
        let state = &self.buds.as_ref()?.state;
        state.left.or(state.right)?;
        Some(
            [Some(state.left), Some(state.right), state.case.map(Some)]
                .into_iter()
                .flatten()
                .collect(),
        )
    }

    fn send(&self, request: Request) {
        let _ = self.requests.send(request);
    }
}

impl ksni::Tray for BudsTray {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }

    fn icon_name(&self) -> String {
        if self.battery_levels().is_some() {
            String::new()
        } else {
            "audio-headphones".into()
        }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.battery_levels()
            .map(|levels| icon::batteries(&levels))
            .into_iter()
            .collect()
    }

    fn status(&self) -> Status {
        if self.buds.is_some() {
            Status::Active
        } else {
            Status::Passive
        }
    }

    fn title(&self) -> String {
        self.buds.as_ref().map_or("Buds".into(), |b| b.name.clone())
    }

    fn tool_tip(&self) -> ToolTip {
        let Some(buds) = &self.buds else {
            return ToolTip {
                title: "No buds connected".into(),
                ..Default::default()
            };
        };
        ToolTip {
            title: buds.name.clone(),
            description: battery_rows(&buds.state).join("\n"),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let Some(buds) = &self.buds else {
            return vec![label("No buds connected"), quit()];
        };
        let state = &buds.state;
        let mut menu =
            vec![label(buds.model.map_or(buds.name.clone(), |m| {
                format!("{} ({})", buds.name, m.name)
            }))];
        menu.extend(battery_rows(state).into_iter().map(label));

        if let Some(anc) = state.anc {
            let modes: Vec<u8> = buds
                .model
                .map_or(ANC_MODES.to_vec(), |m| m.anc_modes().collect());
            let options = modes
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
        let toggles = [
            (
                "Spatial audio",
                state.spatial,
                Request::spatial as fn(bool) -> Request,
            ),
            ("Low latency", state.low_latency, Request::low_latency),
            (
                "In-ear detection",
                state.in_ear_detection,
                Request::in_ear_detection,
            ),
            (
                "Dual connection",
                state.dual_connection,
                Request::dual_connection,
            ),
        ];
        menu.extend(
            toggles
                .into_iter()
                .filter_map(|(name, on, set)| Some(toggle(name, on?, set))),
        );
        if !state.gestures.is_empty() {
            menu.push(submenu(
                "Gestures",
                state
                    .gestures
                    .iter()
                    .map(|&g| gesture(buds.model, g))
                    .collect(),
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
        menu.push(MenuItem::Separator);
        if let Some(firmware) = &state.firmware {
            menu.push(label(format!("Firmware {firmware}")));
        }
        menu.push(quit());
        menu
    }
}

fn battery_rows(state: &State) -> Vec<String> {
    let row = |name: &str, level: Option<Level>| {
        level.map(|l| {
            format!(
                "{name} {}%{}",
                l.percent,
                if l.charging { ", charging" } else { "" }
            )
        })
    };
    [
        row("Left", state.left),
        row("Right", state.right),
        row("Case", state.case),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn equalizer(buds: &Buds) -> Option<MenuItem<BudsTray>> {
    let state = &buds.state;
    let presets = buds.model.map_or(&[][..], |m| m.eq_presets);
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

fn gesture(model: Option<&Model>, slot: Gesture) -> MenuItem<BudsTray> {
    let mut ops = model
        .map_or(&[][..], |m| m.gesture_ops(slot.gesture))
        .to_vec();
    if !ops.contains(&slot.op) {
        ops.push(slot.op);
    }
    let bud = match slot.device {
        LEFT => "Left",
        RIGHT => "Right",
        _ => "Device",
    };
    let options = ops.into_iter().map(|op| (op, op_label(op))).collect();
    submenu(
        &format!("{bud}: {}", gesture_label(slot.gesture)),
        vec![radio(options, Some(slot.op), move |op| {
            Request::gesture(Gesture { op, ..slot })
        })],
    )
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

fn gesture_label(gesture: u8) -> String {
    match gesture {
        1 => "Single press".into(),
        2 => "Double tap".into(),
        3 => "Triple tap".into(),
        5 => "Slide".into(),
        7 => "Hold".into(),
        9 => "Double tap and hold".into(),
        10 => "Rotate".into(),
        11 => "Pinch both".into(),
        n => format!("Gesture {n}"),
    }
}

fn op_label(op: u8) -> String {
    match op {
        1 => "No action".into(),
        2 => "Play/pause".into(),
        3 => "Answer/hang up".into(),
        4 | 26 => "Decline call".into(),
        8 => "Previous track".into(),
        9 => "Next track".into(),
        10 => "Cycle ANC, transparency, off".into(),
        20 => "Cycle ANC, off".into(),
        21 => "Cycle transparency, off".into(),
        22 => "Cycle ANC, transparency".into(),
        11 => "Voice assistant".into(),
        17 => "Low latency".into(),
        18 => "Volume up".into(),
        19 => "Volume down".into(),
        23 => "Volume control".into(),
        24 => "Camera shutter".into(),
        25 => "Mute call".into(),
        27 => "Spatial audio".into(),
        28 | 35 => "Ultra bass".into(),
        29 => "Mic mute".into(),
        31 => "Nothing News".into(),
        32 => "Nothing Radio".into(),
        33 => "Essential Space".into(),
        34 => "EQ preset".into(),
        36 => "Treble enhance".into(),
        37 => "Recording".into(),
        n => format!("Action {n}"),
    }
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
