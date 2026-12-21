//! Nothing earbuds RFCOMM protocol. A frame is `55 ctrl cmd len seq payload crc`, little-endian.
//! Requests use `0xcxxx` (get) and `0xfxxx` (set); the buds reply with bit 15 cleared and push
//! `0xe0xx` events and unsolicited replies with seq 0.

const SOF: u8 = 0x55;
const CTRL_CRC: u16 = 0x20;
const CTRL_HOST: u16 = 0x0160;

pub mod cmd {
    pub const GET_PROTOCOL: u16 = 0xc001;
    pub const GET_BUD_INFO: u16 = 0xc006;
    pub const GET_BATTERY: u16 = 0xc007;
    pub const GET_STATUS: u16 = 0xc00a;
    pub const GET_EXTRA: u16 = 0xc00e;
    pub const GET_GESTURES: u16 = 0xc018;
    pub const GET_MODEL_ID: u16 = 0xc01c;
    pub const GET_ANC: u16 = 0xc01e;
    pub const GET_DUAL: u16 = 0xc027;
    pub const GET_DUAL_DEVICES: u16 = 0xc028;
    pub const GET_CODEC: u16 = 0xc029;
    pub const GET_LOW_LATENCY: u16 = 0xc041;
    pub const GET_FIRMWARE: u16 = 0xc042;
    pub const GET_CUSTOM_EQ: u16 = 0xc044;
    pub const GET_ULTRA_BASS: u16 = 0xc04e;
    pub const GET_SPATIAL: u16 = 0xc04f;
    pub const GET_EQ: u16 = 0xc050;

    pub const SET_FIND: u16 = 0xf002;
    pub const SET_GESTURE: u16 = 0xf003;
    pub const SET_EXTRA: u16 = 0xf004;
    pub const SET_ANC: u16 = 0xf00f;
    pub const SET_FIT_TEST: u16 = 0xf014;
    pub const SET_DUAL: u16 = 0xf01a;
    pub const SET_CONNECT_DEVICE: u16 = 0xf01b;
    pub const SET_CODEC: u16 = 0xf01c;
    pub const SET_EQ: u16 = 0xf01d;
    pub const SET_LOW_LATENCY: u16 = 0xf040;
    pub const SET_CUSTOM_EQ: u16 = 0xf041;
    pub const SET_ULTRA_BASS: u16 = 0xf051;
    pub const SET_SPATIAL: u16 = 0xf052;
    pub const SET_FIT_MODE: u16 = 0xf05d;

    pub const EVT_BATTERY: u16 = 0xe001;
    pub const EVT_STATUS: u16 = 0xe002;
    pub const EVT_ANC: u16 = 0xe003;
    pub const EVT_DUAL_SWITCH: u16 = 0xe006;
    pub const EVT_FIT: u16 = 0xe00d;
    pub const EVT_DUAL_CONNECT: u16 = 0xe00e;
}

pub const LEFT: u8 = 2;
pub const RIGHT: u8 = 3;
const CASE: u8 = 4;
const CODEC_LDAC: u8 = 2;
const FEATURE_IN_EAR: u8 = 1;
const ANC_TYPE_MODE: u8 = 1;
const BAND_LEN: usize = 13;

#[derive(Debug, PartialEq)]
pub struct Frame {
    pub cmd: u16,
    pub seq: u8,
    pub payload: Vec<u8>,
}

pub fn encode(cmd: u16, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![SOF];
    frame.extend(CTRL_HOST.to_le_bytes());
    frame.extend(cmd.to_le_bytes());
    frame.extend((payload.len() as u16).to_le_bytes());
    frame.push(seq);
    frame.extend(payload);
    frame.extend(crc16(&frame).to_le_bytes());
    frame
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xffff, |crc, &b| {
        (0..8).fold(crc ^ u16::from(b), |c, _| {
            if c & 1 != 0 {
                (c >> 1) ^ 0xa001
            } else {
                c >> 1
            }
        })
    })
}

/// Reassembles frames from arbitrary stream chunks, dropping bytes that fail the CRC.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }
}

impl Iterator for Decoder {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        loop {
            let start = self
                .buf
                .iter()
                .position(|&b| b == SOF)
                .unwrap_or(self.buf.len());
            self.buf.drain(..start);
            if self.buf.len() < 8 {
                return None;
            }
            let ctrl = u16::from_le_bytes([self.buf[1], self.buf[2]]);
            let body = 8 + usize::from(u16::from_le_bytes([self.buf[5], self.buf[6]]));
            let total = body + if ctrl & CTRL_CRC != 0 { 2 } else { 0 };
            if self.buf.len() < total {
                return None;
            }
            if ctrl & CTRL_CRC != 0
                && crc16(&self.buf[..body]).to_le_bytes() != self.buf[body..total]
            {
                self.buf.drain(..1);
                continue;
            }
            let frame = Frame {
                cmd: u16::from_le_bytes([self.buf[3], self.buf[4]]),
                seq: self.buf[7],
                payload: self.buf[8..body].to_vec(),
            };
            self.buf.drain(..total);
            return Some(frame);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub percent: u8,
    pub charging: bool,
}

/// One custom EQ filter. `kind` 0 is the bass shelf, 1 the mid peak, 2 the treble shelf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub kind: u8,
    pub gain: f32,
    pub freq: f32,
    pub q: f32,
}

impl Band {
    fn decode(b: &[u8]) -> Self {
        let f32_at =
            |i: usize| f32::from_le_bytes(b[i..i + 4].try_into().expect("band is 13 bytes"));
        Self {
            kind: b[0],
            gain: f32_at(1),
            freq: f32_at(5),
            q: f32_at(9),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gesture {
    pub device: u8,
    pub button: u8,
    pub gesture: u8,
    pub op: u8,
}

/// A host the buds are paired with. `address` is in wire order, reversed from the usual notation.
#[derive(Clone, Debug, PartialEq)]
pub struct DualDevice {
    pub address: [u8; 6],
    pub name: String,
    pub connected: bool,
    pub this_host: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Testing,
    /// Left and right: 0 good, 1 poor, 2 not in ear.
    Result([u8; 2]),
}

/// Last known value of each setting; `None` until the buds report it, and never reported
/// by models that lack the feature.
#[derive(Debug, Default)]
pub struct State {
    pub left: Option<Level>,
    pub right: Option<Level>,
    pub case: Option<Level>,
    pub anc: Option<u8>,
    pub eq_preset: Option<u8>,
    pub custom_eq: Vec<Band>,
    pub spatial: Option<bool>,
    pub ultra_bass: Option<(bool, u8)>,
    pub low_latency: Option<bool>,
    pub in_ear_detection: Option<bool>,
    pub dual_connection: Option<bool>,
    pub dual_devices: Vec<DualDevice>,
    dual_pages: Vec<DualDevice>,
    dual_next_page: u8,
    pub ldac: Option<bool>,
    pub fit: Option<Fit>,
    pub gestures: Vec<Gesture>,
    pub firmware: Option<String>,
    /// Per-bud flags by device id: left, right, case.
    pub status: [Option<u8>; 3],
    pub bud_firmware: [Option<String>; 2],
    pub serials: [Option<String>; 2],
    pub model_id: Option<u16>,
}

const STATUS_IN_CASE: u8 = 0x01;
const STATUS_IN_EAR: u8 = 0x04;
const STATUS_CONNECTED: u8 = 0x80;
const INFO_FIRMWARE: u8 = 2;
const INFO_SERIAL: u8 = 4;

impl State {
    /// "ear", "case", "out" (connected, neither), "gone" (not connected), or "" (not reported).
    fn set_status(&mut self, id: u8, flags: u8) {
        if let Some(slot) = id
            .checked_sub(LEFT)
            .and_then(|i| self.status.get_mut(usize::from(i)))
        {
            *slot = Some(flags);
        }
    }

    pub fn bud_state(&self, id: u8) -> &'static str {
        let Some(flags) = id
            .checked_sub(LEFT)
            .and_then(|i| self.status.get(usize::from(i)))
        else {
            return "";
        };
        match flags {
            None => "",
            Some(f) if f & STATUS_IN_CASE != 0 => "case",
            Some(f) if f & STATUS_CONNECTED == 0 => "gone",
            Some(f) if f & STATUS_IN_EAR != 0 => "ear",
            Some(_) => "out",
        }
    }
}

/// `bud,field,value` lines after a count byte.
fn bud_info(p: &[u8]) -> impl Iterator<Item = (u8, u8, String)> + '_ {
    String::from_utf8_lossy(p.get(1..).unwrap_or_default())
        .split(['\n', '\r', '\0'])
        .filter_map(|line| {
            let mut f = line.splitn(3, ',');
            Some((
                f.next()?.trim().parse().ok()?,
                f.next()?.trim().parse().ok()?,
                f.next()?.trim().into(),
            ))
        })
        .collect::<Vec<_>>()
        .into_iter()
}

fn pairs(p: &[u8]) -> impl Iterator<Item = (u8, u8)> + '_ {
    let count = p.first().map_or(0, |&n| usize::from(n));
    p.get(1..)
        .unwrap_or_default()
        .chunks_exact(2)
        .take(count)
        .map(|c| (c[0], c[1]))
}

fn dual_devices(mut p: &[u8], count: u8) -> Vec<DualDevice> {
    let mut devices = Vec::new();
    for _ in 0..count {
        let Some((&[flags, a0, a1, a2, a3, a4, a5, len], tail)) = p.split_first_chunk() else {
            break;
        };
        let truncated = len & 0x80 != 0;
        let n = if truncated { 31 } else { usize::from(len) };
        let Some((name, tail)) = tail.split_at_checked(n) else {
            break;
        };
        let mut name = String::from_utf8_lossy(name).into_owned();
        if truncated {
            name.push_str("...");
        }
        devices.push(DualDevice {
            address: [a0, a1, a2, a3, a4, a5],
            name,
            connected: flags & 0xf == 1,
            this_host: flags >> 4 == 1,
        });
        p = tail;
    }
    devices
}

impl State {
    pub fn apply(&mut self, frame: &Frame) {
        let p = frame.payload.as_slice();
        let flag = |on: u8| p.first().map(|&b| b == on);
        match frame.cmd | 0x8000 {
            cmd::GET_BATTERY | cmd::EVT_BATTERY => {
                (self.left, self.right, self.case) = (None, None, None);
                for (id, value) in pairs(p).filter(|&(_, v)| v & 0x7f <= 100) {
                    let level = Some(Level {
                        percent: value & 0x7f,
                        charging: value & 0x80 != 0,
                    });
                    match id {
                        LEFT => self.left = level,
                        RIGHT => self.right = level,
                        CASE => self.case = level,
                        _ => {}
                    }
                }
            }
            cmd::GET_STATUS | cmd::EVT_STATUS => {
                self.status = [None; 3];
                let entries: Vec<_> = pairs(p).filter(|&(id, _)| id != 0).collect();
                let buds: Vec<_> = entries
                    .iter()
                    .filter(|&&(id, _)| id == LEFT || id == RIGHT)
                    .collect();
                for &(id, flags) in &entries {
                    self.set_status(id, flags);
                }
                // While the right bud is primary, location bits trail the ids but still list left
                // first; the connected bit stays with the id.
                if let [&(_, first), &(_, second)] = buds[..] {
                    for (side, location) in [(LEFT, first), (RIGHT, second)] {
                        let connected = buds
                            .iter()
                            .find(|&&&(id, _)| id == side)
                            .map_or(0, |&&(_, f)| f & STATUS_CONNECTED);
                        self.set_status(side, location & !STATUS_CONNECTED | connected);
                    }
                }
            }
            cmd::GET_BUD_INFO => {
                for (id, field, value) in bud_info(p) {
                    let Some(i) = id.checked_sub(LEFT).map(usize::from).filter(|&i| i < 2) else {
                        continue;
                    };
                    match field {
                        INFO_FIRMWARE => self.bud_firmware[i] = Some(value),
                        INFO_SERIAL => self.serials[i] = Some(value),
                        _ => {}
                    }
                }
            }
            cmd::GET_MODEL_ID => self.model_id = p.first_chunk().map(|&b| u16::from_le_bytes(b)),
            cmd::GET_ANC | cmd::EVT_ANC => {
                if let Some(t) = p.chunks_exact(3).find(|t| t[0] == ANC_TYPE_MODE) {
                    self.anc = Some(t[1]);
                }
            }
            cmd::GET_EQ => self.eq_preset = p.first().copied(),
            cmd::GET_CUSTOM_EQ => {
                let count = p.first().map_or(0, |&n| usize::from(n));
                self.custom_eq = p
                    .get(5..)
                    .unwrap_or_default()
                    .chunks_exact(BAND_LEN)
                    .take(count)
                    .map(Band::decode)
                    .collect();
            }
            cmd::GET_SPATIAL => self.spatial = flag(1),
            cmd::GET_ULTRA_BASS => self.ultra_bass = (p.len() >= 2).then(|| (p[0] == 1, p[1])),
            cmd::GET_LOW_LATENCY => self.low_latency = flag(1),
            cmd::GET_EXTRA => {
                self.in_ear_detection = pairs(p)
                    .find(|&(f, _)| f == FEATURE_IN_EAR)
                    .map(|(_, v)| v == 1);
            }
            cmd::GET_DUAL => self.dual_connection = flag(1),
            cmd::GET_CODEC => self.ldac = flag(CODEC_LDAC),
            cmd::EVT_FIT => {
                if let &[left, right] = p {
                    self.fit = Some(Fit::Result([left, right]));
                }
            }
            cmd::SET_FIT_TEST if p == [1] => self.fit = None,
            cmd::GET_DUAL_DEVICES => {
                let [total, page, count, rest @ ..] = p else {
                    return;
                };
                if *page == 0 {
                    self.dual_pages.clear();
                    self.dual_next_page = 0;
                }
                // Overlapping refreshes interleave their pages; keep only one in-order run.
                if *page != self.dual_next_page {
                    return;
                }
                self.dual_next_page += 1;
                self.dual_pages.extend(dual_devices(rest, *count));
                if *page >= total.saturating_sub(1) {
                    self.dual_devices = std::mem::take(&mut self.dual_pages);
                }
            }
            cmd::GET_GESTURES => {
                let count = p.first().map_or(0, |&n| usize::from(n));
                self.gestures = p
                    .get(1..)
                    .unwrap_or_default()
                    .chunks_exact(4)
                    .take(count)
                    .map(|g| Gesture {
                        device: g[0],
                        button: g[1],
                        gesture: g[2],
                        op: g[3],
                    })
                    .collect();
            }
            cmd::GET_FIRMWARE => self.firmware = Some(String::from_utf8_lossy(p).into_owned()),
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct Request {
    pub cmd: u16,
    pub payload: Vec<u8>,
}

impl Request {
    pub fn query(cmd: u16) -> Self {
        let payload = match cmd {
            cmd::GET_ANC => vec![3],
            cmd::GET_DUAL_DEVICES => vec![0],
            _ => vec![],
        };
        Self { cmd, payload }
    }

    /// The getter that reads back what this set changed.
    pub fn readback(&self) -> Option<Self> {
        let get = match self.cmd {
            cmd::SET_GESTURE => cmd::GET_GESTURES,
            cmd::SET_EXTRA => cmd::GET_EXTRA,
            cmd::SET_ANC => cmd::GET_ANC,
            cmd::SET_DUAL => cmd::GET_DUAL,
            cmd::SET_CONNECT_DEVICE => cmd::GET_DUAL_DEVICES,
            cmd::SET_EQ => cmd::GET_EQ,
            cmd::SET_LOW_LATENCY => cmd::GET_LOW_LATENCY,
            cmd::SET_CUSTOM_EQ => cmd::GET_CUSTOM_EQ,
            cmd::SET_ULTRA_BASS => cmd::GET_ULTRA_BASS,
            cmd::SET_SPATIAL => cmd::GET_SPATIAL,
            _ => return None,
        };
        Some(Self::query(get))
    }

    fn set(cmd: u16, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            cmd,
            payload: payload.into(),
        }
    }

    pub fn anc(mode: u8) -> Self {
        Self::set(cmd::SET_ANC, [ANC_TYPE_MODE, mode, 0])
    }

    pub fn eq_preset(preset: u8) -> Self {
        Self::set(cmd::SET_EQ, [preset])
    }

    pub fn custom_eq(bands: &[Band]) -> Self {
        let mut payload = vec![bands.len() as u8];
        payload.extend(0f32.to_le_bytes());
        for b in bands {
            payload.push(b.kind);
            for v in [b.gain, b.freq, b.q] {
                payload.extend(v.to_le_bytes());
            }
        }
        Self::set(cmd::SET_CUSTOM_EQ, payload)
    }

    pub fn spatial(on: bool) -> Self {
        Self::set(cmd::SET_SPATIAL, [u8::from(on)])
    }

    pub fn ultra_bass(on: bool, level: u8) -> Self {
        Self::set(cmd::SET_ULTRA_BASS, [u8::from(on), level])
    }

    pub fn low_latency(on: bool) -> Self {
        Self::set(cmd::SET_LOW_LATENCY, [if on { 1 } else { 2 }])
    }

    pub fn in_ear_detection(on: bool) -> Self {
        Self::set(cmd::SET_EXTRA, [1, FEATURE_IN_EAR, u8::from(on)])
    }

    pub fn dual_connection(on: bool) -> Self {
        Self::set(cmd::SET_DUAL, [u8::from(on)])
    }

    pub fn ldac(on: bool) -> Self {
        Self::set(cmd::SET_CODEC, [if on { CODEC_LDAC } else { 0 }])
    }

    pub fn fit_test() -> Self {
        Self::set(cmd::SET_FIT_MODE, [1])
    }

    pub fn connect_device(address: [u8; 6], on: bool) -> Self {
        let mut payload = vec![u8::from(on)];
        payload.extend(address);
        Self::set(cmd::SET_CONNECT_DEVICE, payload)
    }

    /// The request that continues the device list or the fit test after this frame.
    pub fn after(frame: &Frame) -> Option<Self> {
        match (frame.cmd | 0x8000, frame.payload.as_slice()) {
            (cmd::GET_DUAL_DEVICES, &[total, page, ..]) if page < total.saturating_sub(1) => {
                Some(Self::set(cmd::GET_DUAL_DEVICES, [page + 1]))
            }
            // Status events miss buds going back in, but an ANC or battery event follows each change.
            (cmd::EVT_BATTERY | cmd::EVT_STATUS | cmd::EVT_ANC, _) => {
                Some(Self::query(cmd::GET_STATUS))
            }
            // The case level only arrives while a bud is docked, so catch it on every status change.
            (cmd::GET_STATUS, _) => Some(Self::query(cmd::GET_BATTERY)),
            (cmd::EVT_DUAL_CONNECT | cmd::EVT_DUAL_SWITCH, _) => {
                Some(Self::query(cmd::GET_DUAL_DEVICES))
            }
            (cmd::SET_FIT_MODE, [1]) => Some(Self::set(cmd::SET_FIT_TEST, [1])),
            // A refused start acks 1; otherwise the result ends the test.
            (cmd::SET_FIT_TEST, [1]) | (cmd::EVT_FIT, _) => Some(Self::set(cmd::SET_FIT_MODE, [0])),
            _ => None,
        }
    }

    pub fn gesture(g: Gesture) -> Self {
        Self::set(cmd::SET_GESTURE, [1, g.device, g.button, g.gesture, g.op])
    }

    pub fn find(bud: u8, ring: bool) -> Self {
        Self::set(cmd::SET_FIND, [bud, u8::from(ring)])
    }
}

/// Getters run on connect and on each refresh, protocol version first since it activates the link.
pub fn queries() -> impl Iterator<Item = Request> {
    [
        cmd::GET_PROTOCOL,
        cmd::GET_BATTERY,
        cmd::GET_STATUS,
        cmd::GET_BUD_INFO,
        cmd::GET_MODEL_ID,
        cmd::GET_ANC,
        cmd::GET_EQ,
        cmd::GET_CUSTOM_EQ,
        cmd::GET_SPATIAL,
        cmd::GET_ULTRA_BASS,
        cmd::GET_LOW_LATENCY,
        cmd::GET_EXTRA,
        cmd::GET_DUAL,
        cmd::GET_DUAL_DEVICES,
        cmd::GET_CODEC,
        cmd::GET_GESTURES,
        cmd::GET_FIRMWARE,
    ]
    .into_iter()
    .map(Request::query)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    #[test]
    fn battery_report_drops_absent_buds() {
        let mut state = State::default();
        for payload in [&[3, 2, 0x5f, 3, 0x50, 4, 0x0f][..], &[1, 3, 0x50]] {
            state.apply(&Frame {
                cmd: cmd::EVT_BATTERY,
                seq: 0,
                payload: payload.to_vec(),
            });
        }
        assert_eq!(state.left, None);
        assert_eq!(state.case, None);
        assert_eq!(state.right.map(|l| l.percent), Some(80));
    }

    #[test]
    fn decodes_bud_status() {
        let mut state = State::default();
        let apply = |state: &mut State, cmd, payload: &str| {
            state.apply(&Frame {
                cmd,
                seq: 0,
                payload: hex(payload),
            })
        };
        apply(&mut state, 0x400a, "03 03 84 02 84 00 00");
        assert_eq!(state.bud_state(LEFT), "ear");
        assert_eq!(state.bud_state(RIGHT), "ear");
        assert_eq!(state.bud_state(CASE), "");
        apply(&mut state, cmd::EVT_STATUS, "03 03 85 02 04 04 84");
        assert_eq!(state.bud_state(LEFT), "case");
        assert_eq!(state.bud_state(RIGHT), "ear");
        assert_eq!(state.bud_state(CASE), "ear");
        apply(&mut state, cmd::GET_STATUS, "03 03 81 02 82 04 01");
        assert_eq!(state.bud_state(LEFT), "case");
        assert_eq!(state.bud_state(RIGHT), "out");
        apply(&mut state, cmd::GET_STATUS, "03 03 81 02 04 04 01");
        assert_eq!(state.status[0], Some(0x01));
        assert_eq!(state.bud_state(RIGHT), "ear");
        apply(&mut state, cmd::EVT_STATUS, "01 02 80");
        assert_eq!(state.bud_state(LEFT), "out");
        assert_eq!(state.bud_state(RIGHT), "");
    }

    #[test]
    fn decodes_bud_info_and_model_id() {
        let mut state = State::default();
        let mut payload = vec![4];
        payload.extend(b"2,2,1.0.1.54\n3,2,1.0.1.55\n2,4,SN-L\n3,4,SN-R");
        state.apply(&Frame {
            cmd: 0x4006,
            seq: 0,
            payload,
        });
        assert_eq!(
            state.bud_firmware,
            [Some("1.0.1.54".into()), Some("1.0.1.55".into())]
        );
        assert_eq!(state.serials, [Some("SN-L".into()), Some("SN-R".into())]);
        state.apply(&Frame {
            cmd: 0x401c,
            seq: 0,
            payload: hex("84 b1"),
        });
        assert_eq!(state.model_id, Some(0xb184));
    }

    #[test]
    fn decodes_dual_device_list() {
        let pages = [
            "03 00 01 11 ee 71 89 1e e9 5c 06 63 61 6e 74 6f 72",
            "03 01 01 00 19 be 50 2b d5 e8 08 50 69 78 65 6c 20 38 61",
            "03 02 01 00 ec e4 08 56 9e 84 07 66 6f 75 72 69 65 72",
        ];
        let mut state = State::default();
        let mut next = Vec::new();
        for page in [0, 0, 1, 1, 2, 2].map(|i| pages[i]) {
            let frame = Frame {
                cmd: 0x4028,
                seq: 1,
                payload: hex(page),
            };
            state.apply(&frame);
            next.extend(Request::after(&frame).map(|r| r.payload));
        }
        assert_eq!(next, [[1], [1], [2], [2]]);
        assert_eq!(
            state
                .dual_devices
                .iter()
                .map(|d| (&*d.name, d.connected, d.this_host))
                .collect::<Vec<_>>(),
            [
                ("cantor", true, true),
                ("Pixel 8a", false, false),
                ("fourier", false, false)
            ]
        );
        assert_eq!(
            state.dual_devices[1].address,
            [0x19, 0xbe, 0x50, 0x2b, 0xd5, 0xe8]
        );

        let event = Frame {
            cmd: cmd::EVT_DUAL_CONNECT,
            seq: 0,
            payload: hex("00 19 be 50 2b d5 e8 01"),
        };
        assert_eq!(Request::after(&event).unwrap().cmd, cmd::GET_DUAL_DEVICES);
    }

    #[test]
    fn decodes_captured_frames() {
        let battery = hex("55 20 01 01 e0 07 00 00 03 02 5f 03 5f 04 0f 39 46");
        let anc = hex("55 20 01 03 e0 06 00 00 01 07 00 02 01 00 48 04");
        let mut stream = vec![0xaa];
        stream.extend(&battery);
        stream.extend(&anc);

        let mut decoder = Decoder::default();
        let mut state = State::default();
        for chunk in stream.chunks(5) {
            decoder.push(chunk);
            decoder.by_ref().for_each(|f| state.apply(&f));
        }
        assert_eq!(
            state.left,
            Some(Level {
                percent: 95,
                charging: false
            })
        );
        assert_eq!(
            state.case,
            Some(Level {
                percent: 15,
                charging: false
            })
        );
        assert_eq!(state.anc, Some(7));

        for (cmd, payload) in [(0x4029, [2].as_slice()), (cmd::EVT_FIT, &[0, 1])] {
            state.apply(&Frame {
                cmd,
                seq: 1,
                payload: payload.to_vec(),
            });
        }
        assert_eq!(state.ldac, Some(true));
        assert_eq!(state.fit, Some(Fit::Result([0, 1])));

        let bands = [
            Band {
                kind: 1,
                gain: 0.0,
                freq: 980.0,
                q: 0.66,
            },
            Band {
                kind: 2,
                gain: -6.0,
                freq: 3500.0,
                q: 1.0,
            },
            Band {
                kind: 0,
                gain: 6.0,
                freq: 140.0,
                q: 0.8,
            },
        ];
        let set = Request::custom_eq(&bands);
        decoder.push(&encode(
            set.readback().unwrap().cmd & 0x7fff,
            1,
            &set.payload,
        ));
        state.apply(&decoder.next().unwrap());
        assert_eq!(state.custom_eq, bands);
    }
}
