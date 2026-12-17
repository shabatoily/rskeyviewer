use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

pub const WIDTH: i32 = 840;
pub const HEIGHT: i32 = 560;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tile {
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
            self.h = snap(self.h + dy).clamp(48, HEIGHT - self.y);
        } else {
            self.x = snap(self.x + dx).clamp(0, WIDTH - self.w);
            self.y = snap(self.y + dy).clamp(0, HEIGHT - self.h);
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Layout {
    pub tiles: Vec<Tile>,
    pub grid: bool,
    pub top: bool,
    pub clear: bool,
    pub passthrough: bool,
    pub counts: bool,
    pub kps: bool,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            tiles: vec![],
            grid: true,
            top: true,
            clear: false,
            passthrough: false,
            counts: true,
            kps: true,
        }
    }
}
impl Layout {
    pub fn add(&mut self, code: u16) -> Result<usize, &'static str> {
        if self.tiles.iter().any(|t| t.code == code) {
            return Err("Already registered");
        }
        for y in (0..=HEIGHT - 56).step_by(56) {
            for x in (0..=WIDTH - 56).step_by(64) {
                if self
                    .tiles
                    .iter()
                    .all(|t| x + 56 <= t.x || y + 48 <= t.y || x >= t.x + t.w || y >= t.y + t.h)
                {
                    let index = self.tiles.len();
                    self.tiles.push(Tile {
                        code,
                        x,
                        y,
                        w: 56,
                        h: 48,
                    });
                    return Ok(index);
                }
            }
        }
        Err("No free space. Move or resize a key.")
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            other => other?,
        };
        let layout: Self = serde_json::from_slice(&bytes)?;
        for (i, t) in layout.tiles.iter().enumerate() {
            if t.code >= 128
                || layout.tiles[..i].iter().any(|a| a.code == t.code)
                || !(40..=WIDTH).contains(&t.w)
                || !(48..=HEIGHT).contains(&t.h)
                || !(0..=WIDTH - t.w).contains(&t.x)
                || !(0..=HEIGHT - t.h).contains(&t.y)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid key layout",
                ));
            }
        }
        Ok(layout)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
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
        assert_eq!(l.tiles[0].h, 48);
    }
    #[test]
    fn restore_and_validate() {
        let p = std::env::temp_dir().join(format!("rskey-{}.json", std::process::id()));
        let mut l = Layout::default();
        l.add(56).unwrap();
        l.passthrough = true;
        l.save(&p).unwrap();
        assert_eq!(Layout::load(&p).unwrap(), l);
        l.tiles[0].code = 128;
        l.save(&p).unwrap();
        assert!(Layout::load(&p).is_err());
        fs::remove_file(p).unwrap();
    }
}
