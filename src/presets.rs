use crate::layout::Layout;
use crate::messages::{error as errors, preset};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

pub const FONTS: [&str; 6] = [
    "System",
    "Helvetica",
    "Menlo",
    "Courier",
    "Georgia",
    "Avenir",
];
pub const FADES: [u16; 9] = [0, 50, 100, 150, 200, 300, 500, 750, 1000];

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Style {
    pub background: [Option<u32>; 2],
    pub foreground: [Option<u32>; 2],
    pub border: [Option<u32>; 2],
    pub width: [Option<u8>; 2],
    pub font: [Option<u8>; 2],
    pub size: [Option<u8>; 2],
    pub fade_ms: Option<u16>,
}
impl Style {
    pub fn font_name(&self, index: usize) -> &'static str {
        FONTS[self.font[index].unwrap_or(0) as usize]
    }
    fn valid(&self) -> bool {
        self.width.iter().flatten().all(|&w| w <= 6)
            && self
                .font
                .iter()
                .flatten()
                .all(|&f| (f as usize) < FONTS.len())
            && self.size.iter().flatten().all(|n| (8..=48).contains(n))
            && self.fade_ms.is_none_or(|v| FADES.contains(&v))
            && self
                .foreground
                .iter()
                .chain(&self.background)
                .chain(&self.border)
                .flatten()
                .all(|&v| v <= 0xffffff)
    }
    pub fn resolve(&self, base: &Self) -> Self {
        let mut out = *self;
        for i in 0..2 {
            out.background[i] = self.background[i].or(base.background[i]);
            out.foreground[i] = self.foreground[i].or(base.foreground[i]);
            out.border[i] = self.border[i].or(base.border[i]);
            out.width[i] = self.width[i].or(base.width[i]);
            out.font[i] = self.font[i].or(base.font[i]);
            out.size[i] = self.size[i].or(base.size[i]);
        }
        out.fade_ms = self.fade_ms.or(base.fade_ms);
        out
    }
    pub fn differences(mut self, base: &Self) -> Self {
        for i in 0..2 {
            if self.background[i] == base.background[i] {
                self.background[i] = None
            }
            if self.foreground[i] == base.foreground[i] {
                self.foreground[i] = None
            }
            if self.border[i] == base.border[i] {
                self.border[i] = None
            }
            if self.width[i] == base.width[i] {
                self.width[i] = None
            }
            if self.font[i] == base.font[i] {
                self.font[i] = None
            }
            if self.size[i] == base.size[i] {
                self.size[i] = None
            }
        }
        if self.fade_ms == base.fade_ms {
            self.fade_ms = None
        }
        self
    }
    pub fn standard() -> Self {
        Self {
            background: [Some(0x555555), Some(0x007aff)],
            foreground: [Some(0xffffff); 2],
            border: [Some(0x909090), Some(0xffffff)],
            width: [Some(0), Some(2)],
            font: [Some(0); 2],
            size: [Some(20), Some(12)],
            fade_ms: Some(0),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Presets {
    #[serde(default)]
    pub builtins_installed: bool,
    #[serde(default)]
    pub mouse_installed: bool,
    pub active: String,
    pub layouts: BTreeMap<String, Layout>,
}
impl Default for Presets {
    fn default() -> Self {
        Self {
            builtins_installed: false,
            mouse_installed: false,
            active: "Default".into(),
            layouts: BTreeMap::from([("Default".into(), Layout::default())]),
        }
    }
}
impl Presets {
    pub fn current(&self) -> &Layout {
        &self.layouts[&self.active]
    }
    pub fn update(&mut self, l: Layout) {
        self.layouts.insert(self.active.clone(), l);
    }
    pub fn add(&mut self, name: &str, duplicate: bool, rename: bool) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
            return Err(preset::NAME_LENGTH);
        }
        if self.layouts.contains_key(name) {
            return Err(preset::NAME_TAKEN);
        }
        let l = if rename {
            self.layouts.remove(&self.active).unwrap()
        } else if duplicate {
            self.current().clone()
        } else {
            Layout::default()
        };
        self.active = name.into();
        self.update(l);
        Ok(())
    }
    pub fn delete(&mut self) {
        self.layouts.remove(&self.active);
        if let Some(name) = self.layouts.keys().next() {
            self.active = name.clone()
        } else {
            self.active = "Default".into();
            self.update(Layout::default())
        }
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        // 이전 단일 배치 파일은 첫 저장 전까지 그대로 유지
        let value: serde_json::Value = serde_json::from_slice(&bytes)?;
        let mut out: Self = if value.get("layouts").is_some() {
            serde_json::from_value(value)?
        } else {
            let mut p = Self::default();
            p.update(serde_json::from_value(value)?);
            p
        };
        if !out.layouts.contains_key(&out.active) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                errors::ACTIVE_PRESET,
            ));
        }
        for layout in out.layouts.values_mut() {
            if !layout.style.valid() || layout.tiles.iter().any(|t| !t.style.valid()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    errors::INVALID_STYLE,
                ));
            }
            layout.style = layout.style.resolve(&Style::standard());
            layout.validate()?
        }
        Ok(out)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        self.save_transition(path, None)
    }
    pub fn save_transition(
        &self,
        path: &Path,
        record: Option<&crate::stats::Record>,
    ) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        let commit = || fs::rename(&tmp, path);
        let result = match record {
            Some(r) => {
                crate::storage::save_before_switch(&path.with_file_name("sessions"), r, commit)
            }
            None => commit(),
        };
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_duplicate_restore_delete() {
        let path = std::env::temp_dir().join(format!("rskey-profiles-{}.json", std::process::id()));
        fs::write(&path,br#"{"tiles":[{"code":2,"x":0,"y":0,"w":56,"h":48}],"grid":true,"top":true,"clear":true,"passthrough":false,"counts":true,"kps":true}"#).unwrap();
        let mut p = Presets::load(&path).unwrap();
        assert!(p.current().clear);
        assert_eq!(p.current().style.fade_ms, Some(0));
        p.add("Game", true, false).unwrap();
        let mut l = p.current().clone();
        l.tiles[0].x = 160;
        l.tiles[0].style.fade_ms = Some(150);
        p.update(l);
        assert_eq!(p.layouts["Default"].tiles[0].x, 0);
        assert!(p.add("Default", false, true).is_err());
        p.add("Renamed", false, true).unwrap();
        p.save(&path).unwrap();
        let mut restored = Presets::load(&path).unwrap();
        assert_eq!(p, restored);
        assert_eq!(restored.active, "Renamed");
        restored.delete();
        assert_eq!(restored.active, "Default");
        restored.delete();
        assert_eq!(restored, Presets::default());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn failed_session_write_keeps_active_preset() {
        let dir = std::env::temp_dir().join(format!("rskey-switch-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut next = Presets::default();
        next.save(&path).unwrap();
        next.add("Other", false, false).unwrap();
        let mut session = crate::stats::Session::default();
        session.resume(std::time::Duration::ZERO);
        session.press(2, std::time::Duration::ZERO);
        let blocked = dir.join("sessions");
        fs::write(&blocked, b"blocked").unwrap();
        assert!(next.save_transition(&path, Some(&session.record)).is_err());
        assert_eq!(Presets::load(&path).unwrap().active, "Default");
        fs::remove_file(&blocked).unwrap();
        let invalid = dir.join("blocked.json");
        fs::create_dir(&invalid).unwrap();
        assert!(
            next.save_transition(&invalid, Some(&session.record))
                .is_err()
        );
        assert!(crate::storage::list(&blocked).unwrap().is_empty());
        assert_eq!(Presets::load(&path).unwrap().active, "Default");
        fs::remove_dir(invalid).unwrap();
        next.save_transition(&path, Some(&session.record)).unwrap();
        assert_eq!(Presets::load(&path).unwrap().active, "Other");
        let files = crate::storage::list(&blocked).unwrap();
        assert_eq!(files.len(), 1);
        session.record.preset = "Collision".into();
        let collision = next
            .save_transition(&path, Some(&session.record))
            .unwrap_err();
        assert_eq!(collision.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(crate::storage::read(&files[0]).unwrap().preset, "Default");
        fs::remove_file(blocked.join("history.redb")).unwrap();
        fs::remove_dir(blocked).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn inherits_only_unmodified_fields() {
        let mut base = Style::standard();
        let mut custom = base;
        custom.background[1] = Some(0x123456);
        let overrides = custom.differences(&base);
        base.size[0] = Some(30);
        base.background[1] = Some(0x445566);
        let result = overrides.resolve(&base);
        assert_eq!(result.size[0], Some(30));
        assert_eq!(result.background[1], Some(0x123456));
        assert_eq!(Style::default().resolve(&base), base);
    }
}
