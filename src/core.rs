use std::sync::{Mutex, MutexGuard};

use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

use crate::memory::{self, Memory, Seen};
use crate::model::{ANC_MODES, Model};
use crate::protocol::{Fit, Frame, Gesture, Level, Request, State};

/// The one copy of the buds' state, read by the tray and the D-Bus service.
pub struct Hub {
    core: Mutex<Core>,
    requests: UnboundedSender<Request>,
    changed: watch::Sender<()>,
}

pub struct Core {
    pub buds: Option<Buds>,
    pub memory: Memory,
}

pub struct Buds {
    pub address: String,
    pub name: String,
    pub model: Option<&'static Model>,
    pub state: State,
}

pub struct Toggle {
    pub key: &'static str,
    pub label: &'static str,
    pub get: fn(&State) -> Option<bool>,
    pub set: fn(bool) -> Request,
}

pub const TOGGLES: [Toggle; 5] = [
    Toggle {
        key: "spatial",
        label: "Spatial audio",
        get: |s| s.spatial,
        set: Request::spatial,
    },
    Toggle {
        key: "low_latency",
        label: "Low latency",
        get: |s| s.low_latency,
        set: Request::low_latency,
    },
    Toggle {
        key: "in_ear",
        label: "In-ear detection",
        get: |s| s.in_ear_detection,
        set: Request::in_ear_detection,
    },
    Toggle {
        key: "dual",
        label: "Dual connection",
        get: |s| s.dual_connection,
        set: Request::dual_connection,
    },
    Toggle {
        key: "ldac",
        label: "LDAC",
        get: |s| s.ldac,
        set: Request::ldac,
    },
];

impl Buds {
    pub fn anc_modes(&self) -> Vec<u8> {
        self.model
            .map_or(ANC_MODES.to_vec(), |m| m.anc_modes().collect())
    }

    /// The operations the model offers for the slot's gesture, plus the one currently bound.
    pub fn gesture_ops(&self, slot: Gesture) -> Vec<u8> {
        let mut ops = self
            .model
            .map_or(&[][..], |m| m.gesture_ops(slot.gesture))
            .to_vec();
        if !ops.contains(&slot.op) {
            ops.push(slot.op);
        }
        ops
    }

    pub fn presets(&self) -> &'static [(u8, &'static str)] {
        self.model.map_or(&[], |m| m.eq_presets)
    }
}

impl Hub {
    pub fn new(requests: UnboundedSender<Request>) -> Self {
        Self {
            core: Mutex::new(Core {
                buds: None,
                memory: memory::load(),
            }),
            requests,
            changed: watch::channel(()).0,
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, Core> {
        self.core
            .lock()
            .expect("state lock is never held across a panic")
    }

    pub fn update(&self, f: impl FnOnce(&mut Core)) {
        f(&mut self.lock());
        self.changed.send_replace(());
    }

    pub fn subscribe(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    pub fn send(&self, request: Request) {
        let _ = self.requests.send(request);
    }

    pub fn fit_test(&self) {
        self.update(|c| {
            if let Some(buds) = &mut c.buds {
                buds.state.fit = Some(Fit::Testing);
            }
        });
        self.send(Request::fit_test());
    }
}

impl Core {
    pub fn connected(&mut self, address: String, name: String, model: Option<&'static Model>) {
        let levels = self
            .memory
            .iter()
            .position(|(a, _)| *a == address)
            .map_or([None; 3], |i| self.memory.remove(i).1.levels);
        self.memory.push((
            address.clone(),
            Seen {
                name: name.clone(),
                levels,
            },
        ));
        memory::save(&self.memory);
        self.buds = Some(Buds {
            address,
            name,
            model,
            state: State::default(),
        });
    }

    pub fn disconnected(&mut self) {
        self.buds = None;
    }

    pub fn apply(&mut self, frame: &Frame) {
        let (Some(buds), Some((_, seen))) = (&mut self.buds, self.memory.last_mut()) else {
            return;
        };
        buds.state.apply(frame);
        let state = &buds.state;
        let live = [state.left, state.right, state.case];
        let merged = [0, 1, 2].map(|i| {
            live[i]
                .map(|l| Level {
                    charging: false,
                    ..l
                })
                .or(seen.levels[i])
        });
        if merged != seen.levels {
            seen.levels = merged;
            memory::save(&self.memory);
        }
    }

    /// Left, right and case, each with whether it is live rather than last seen.
    pub fn levels(&self) -> [Option<(Level, bool)>; 3] {
        let live = self
            .buds
            .as_ref()
            .map_or([None; 3], |b| [b.state.left, b.state.right, b.state.case]);
        let seen = self.memory.last().map_or([None; 3], |(_, s)| s.levels);
        [0, 1, 2].map(|i| live[i].map(|l| (l, true)).or(seen[i].map(|l| (l, false))))
    }

    /// Left and right, plus the case once it has reported; `None` until either bud has.
    pub fn battery_levels(&self) -> Option<Vec<Option<Level>>> {
        let [left, right, case] = self.levels().map(|l| l.map(|(l, _)| l));
        left.or(right)?;
        Some(
            [Some(left), Some(right), case.map(Some)]
                .into_iter()
                .flatten()
                .collect(),
        )
    }

    pub fn battery_rows(&self) -> Vec<String> {
        ["Left", "Right", "Case"]
            .into_iter()
            .zip(self.levels())
            .filter_map(|(name, level)| {
                let (l, live) = level?;
                Some(format!(
                    "{name} {}%{}{}",
                    l.percent,
                    if l.charging { ", charging" } else { "" },
                    if live { "" } else { " (last seen)" }
                ))
            })
            .collect()
    }
}

pub fn gesture_label(gesture: u8) -> String {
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

pub fn op_label(op: u8) -> String {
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
