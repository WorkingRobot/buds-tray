//! Nothing earbuds RFCOMM protocol. A frame is `55 ctrl cmd len seq payload crc`, little-endian.
//! Requests use `0xcxxx` (get) and `0xfxxx` (set); the buds reply with bit 15 cleared and push
//! `0xe0xx` events and unsolicited replies with seq 0.

const SOF: u8 = 0x55;
const CTRL_CRC: u16 = 0x20;
const CTRL_HOST: u16 = 0x0160;

pub mod cmd {
    pub const GET_PROTOCOL: u16 = 0xc001;
    pub const GET_BATTERY: u16 = 0xc007;
    pub const GET_EXTRA: u16 = 0xc00e;
    pub const GET_GESTURES: u16 = 0xc018;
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
    pub ldac: Option<bool>,
    pub fit: Option<Fit>,
    pub gestures: Vec<Gesture>,
    pub firmware: Option<String>,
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
                let [_, page, count, rest @ ..] = p else {
                    return;
                };
                let found = dual_devices(rest, *count);
                if *page == 0 {
                    self.dual_devices.clear();
                }
                self.dual_devices
                    .retain(|d| found.iter().all(|f| f.address != d.address));
                self.dual_devices.extend(found);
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
            (cmd::GET_DUAL_DEVICES, &[total, page, ..]) if page + 1 < total => {
                Some(Self::set(cmd::GET_DUAL_DEVICES, [page + 1]))
            }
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
    fn decodes_dual_device_list() {
        let pages = [
            "03 00 01 11 ee 71 89 1e e9 5c 06 63 61 6e 74 6f 72",
            "03 01 01 00 19 be 50 2b d5 e8 08 50 69 78 65 6c 20 38 61",
            "03 02 01 00 ec e4 08 56 9e 84 07 66 6f 75 72 69 65 72",
        ];
        let mut state = State::default();
        let mut next = Vec::new();
        for page in pages {
            let frame = Frame {
                cmd: 0x4028,
                seq: 1,
                payload: hex(page),
            };
            state.apply(&frame);
            next.extend(Request::after(&frame).map(|r| r.payload));
        }
        assert_eq!(next, [[1], [2]]);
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
