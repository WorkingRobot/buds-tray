use ksni::Icon;

use crate::protocol::Level;

const SIZE: usize = 32;
const BAR_WIDTH: usize = 8;
const BAR_GAP: usize = 3;
const BAR_TOP: usize = 6;
const OUTLINE: u32 = 0xff7f8c8d;
const CHARGING: u32 = 0xff3daee9;

/// One battery bar per known level, drawn side by side and filled from the bottom.
pub fn batteries(levels: &[Option<Level>]) -> Icon {
    let mut px = vec![0u32; SIZE * SIZE];
    let width = levels.len() * BAR_WIDTH + levels.len().saturating_sub(1) * BAR_GAP;
    let mut x0 = (SIZE - width) / 2;
    for level in levels {
        bar(&mut px, x0, *level);
        x0 += BAR_WIDTH + BAR_GAP;
    }
    Icon {
        width: SIZE as i32,
        height: SIZE as i32,
        data: px.iter().flat_map(|p| p.to_be_bytes()).collect(),
    }
}

fn bar(px: &mut [u32], x0: usize, level: Option<Level>) {
    let (x1, bottom) = (x0 + BAR_WIDTH - 1, SIZE - 1);
    let mut set = |x: usize, y: usize, c: u32| px[y * SIZE + x] = c;
    for x in x0 + 2..=x1 - 2 {
        set(x, BAR_TOP - 2, OUTLINE);
        set(x, BAR_TOP - 1, OUTLINE);
    }
    for x in x0..=x1 {
        set(x, BAR_TOP, OUTLINE);
        set(x, bottom, OUTLINE);
    }
    for y in BAR_TOP..=bottom {
        set(x0, y, OUTLINE);
        set(x1, y, OUTLINE);
    }
    let Some(level) = level else { return };
    let inner = bottom - BAR_TOP - 3;
    let filled = (inner * usize::from(level.percent.min(100))).div_ceil(100);
    let colour = match level.percent {
        _ if level.charging => CHARGING,
        0..20 => 0xffda4453,
        20..50 => 0xfff67400,
        _ => 0xff27ae60,
    };
    for y in bottom - 1 - filled..bottom - 1 {
        for x in x0 + 2..=x1 - 2 {
            set(x, y, colour);
        }
    }
}
