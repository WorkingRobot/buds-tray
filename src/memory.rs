use std::path::PathBuf;
use std::{env, fs};

use crate::protocol::Level;

/// Last known levels of one device: left, right, case.
pub struct Seen {
    pub name: String,
    pub levels: [Option<Level>; 3],
}

/// Devices by address, most recently connected last.
pub type Memory = Vec<(String, Seen)>;

fn path() -> Option<PathBuf> {
    let state = env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/state")))?;
    Some(state.join("buds-tray/levels"))
}

pub fn load() -> Memory {
    let Some(text) = path().and_then(|p| fs::read_to_string(p).ok()) else {
        return Memory::new();
    };
    text.lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            let (address, name) = (f.next()?, f.next()?);
            let mut level = || {
                Some(f.next()?.parse().ok().map(|percent| Level {
                    percent,
                    charging: false,
                }))
            };
            let levels = [level()?, level()?, level()?];
            Some((
                address.into(),
                Seen {
                    name: name.into(),
                    levels,
                },
            ))
        })
        .collect()
}

pub fn save(memory: &Memory) {
    let Some(path) = path() else { return };
    let text: String = memory
        .iter()
        .map(|(address, seen)| {
            let [l, r, c] = seen
                .levels
                .map(|l| l.map_or("-".into(), |l| l.percent.to_string()));
            format!("{address}\t{}\t{l}\t{r}\t{c}\n", seen.name)
        })
        .collect();
    let _ = path.parent().map(fs::create_dir_all);
    let _ = fs::write(path, text);
}
