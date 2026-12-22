use crate::messages::{editor, error as errors};
use crate::presets::Style;
use serde::{Deserialize, Serialize};
use std::io;

// macOS 가상 키 코드 0~127 뒤의 다섯 슬롯은 마우스 전용
pub const MOUSE: u16 = 128;
pub const INPUTS: usize = MOUSE as usize + 5;

pub const WIDTH: i32 = 840;
pub const HEIGHT: i32 = 560;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tile {
    #[serde(default)]
    pub style: Style,
    pub code: u16,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Tile {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
    pub fn drag(&mut self, dx: i32, dy: i32, resize: bool, grid: bool) {
        let snap = |n: i32| if grid { (n + 4).div_euclid(8) * 8 } else { n };
        if resize {
            self.w = snap(self.w + dx).clamp(40, WIDTH - self.x);
            self.h = snap(self.h + dy).clamp(24, HEIGHT - self.y);
        } else {
            self.x = snap(self.x + dx).clamp(0, WIDTH - self.w);
            self.y = snap(self.y + dy).clamp(0, HEIGHT - self.h);
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Layout {
    #[serde(default = "Style::standard")]
    pub style: Style,
    pub tiles: Vec<Tile>,
    pub grid: bool,
    pub top: bool,
    pub clear: bool,
    pub passthrough: bool,
    pub counts: bool,
    pub kps: bool,
    #[serde(default)]
    pub cps: bool,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            style: Style::standard(),
            tiles: vec![],
            grid: true,
            top: true,
            clear: false,
            passthrough: false,
            counts: true,
            kps: true,
            cps: false,
        }
    }
}
impl Layout {
    pub fn has_mouse(&self) -> bool {
        self.tiles.iter().any(|t| t.code >= MOUSE)
    }
    pub fn show_cps(&self) -> bool {
        self.cps && self.has_mouse()
    }
    pub fn add(&mut self, code: u16) -> Result<usize, &'static str> {
        self.add_sized(code, (56, 48))
    }
    pub fn add_sized(&mut self, code: u16, (w, h): (i32, i32)) -> Result<usize, &'static str> {
        if self.tiles.iter().any(|t| t.code == code) {
            return Err(editor::REGISTERED);
        }
        // 크기가 다른 타일의 오른쪽·아래 경계부터 탐색. 여백을 둘 수 없을 때만 맞닿는 배치 허용
        for gap in [8, 0] {
            let candidates = |edge: fn(&Tile) -> i32| {
                let mut positions = vec![0];
                positions.extend(self.tiles.iter().map(|t| edge(t) + gap));
                positions.sort_unstable();
                positions.dedup();
                positions
            };
            let xs = candidates(|t| t.x + t.w);
            for y in candidates(|t| t.y + t.h) {
                if y + h > HEIGHT {
                    break;
                }
                for &x in &xs {
                    if x + w > WIDTH {
                        break;
                    }
                    if self.tiles.iter().all(|t| {
                        x + w + gap <= t.x
                            || y + h + gap <= t.y
                            || x >= t.x + t.w + gap
                            || y >= t.y + t.h + gap
                    }) {
                        let index = self.tiles.len();
                        self.tiles.push(Tile {
                            style: Style::default(),
                            code,
                            x,
                            y,
                            w,
                            h,
                        });
                        return Ok(index);
                    }
                }
            }
        }
        Err(editor::NO_SPACE)
    }
    pub fn validate(&self) -> io::Result<()> {
        let layout = self;
        for (i, t) in layout.tiles.iter().enumerate() {
            if t.code as usize >= INPUTS
                || layout.tiles[..i].iter().any(|a| a.code == t.code)
                || !(40..=WIDTH).contains(&t.w)
                || !(24..=HEIGHT).contains(&t.h)
                || !(0..=WIDTH - t.w).contains(&t.x)
                || !(0..=HEIGHT - t.h).contains(&t.y)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    errors::INVALID_LAYOUT,
                ));
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement() {
        let mut l = Layout::default();
        l.add(2).unwrap();
        assert!(l.add(2).is_err());
        l.tiles[0].drag(73, 4, false, true);
        assert_eq!(l.tiles[0].x, 72);
        l.add(3).unwrap();
        assert_eq!(l.tiles[1].x, 0);
        l.tiles[0].drag(999, -200, true, false);
        assert_eq!(l.tiles[0].w, WIDTH - 72);
        assert_eq!(l.tiles[0].h, 24);
    }
    #[test]
    fn exact_fit_after_resize() {
        let mut layout = Layout::default();
        layout.add_sized(0, (WIDTH - 286, HEIGHT)).unwrap();
        assert!(layout.add_sized(1, (287, 56)).is_err());
        let i = layout.add_sized(49, (286, 56)).unwrap();
        assert_eq!(layout.tiles[i].x, WIDTH - 286);
        layout.validate().unwrap();
    }
    #[test]
    fn restore_and_validate() {
        use crate::presets::Presets;
        use std::fs;
        let p = std::env::temp_dir().join(format!("rskey-{}.json", std::process::id()));
        let mut l = Layout::default();
        l.add(56).unwrap();
        l.passthrough = true;
        fs::write(&p, serde_json::to_vec(&l).unwrap()).unwrap();
        assert_eq!(Presets::load(&p).unwrap().current(), &l);
        l.tiles[0].code = INPUTS as u16;
        fs::write(&p, serde_json::to_vec(&l).unwrap()).unwrap();
        assert!(Presets::load(&p).is_err());
        fs::remove_file(p).unwrap();
    }
}
