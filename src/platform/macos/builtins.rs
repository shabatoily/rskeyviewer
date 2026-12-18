use super::*;
use std::io;
use std::path::Path;

pub(super) fn load(path: &Path) -> io::Result<(Presets, bool)> {
    let mut presets = match Presets::load(path) {
        Ok(saved) => saved,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut fresh = Presets::default();
            fresh.layouts.clear();
            fresh.active = "MacBook".into();
            install(&mut fresh);
            return Ok((fresh, true));
        }
        Err(e) => return Err(e),
    };
    if !presets.builtins_installed || !presets.mouse_installed {
        install(&mut presets);
    }
    Ok((presets, false))
}

pub(super) fn install(presets: &mut Presets) {
    let mut wasd = Layout::default();
    row(&mut wasd, 182, 0, &[13]);
    row(&mut wasd, 0, 64, &[56, 0, 1, 2]);
    row(&mut wasd, 0, 128, &[59, 49]);
    if !presets.mouse_installed {
        let mut mouse = wasd.clone();
        mouse.cps = true;
        mouse.tiles.push(tile(MOUSE, 384, 0, 72, 56));
        mouse.tiles.push(tile(MOUSE + 1, 464, 0, 72, 56));
        presets
            .layouts
            .entry("WASD + Mouse".into())
            .or_insert(mouse);
        presets.mouse_installed = true;
    }
    if presets.builtins_installed {
        return;
    }
    let mut four = Layout::default();
    row(&mut four, 0, 0, &[2, 3]);
    row(&mut four, 168, 0, &[38, 40]);
    let mut seven = Layout::default();
    row(&mut seven, 0, 0, &[1, 2, 3, 49, 38, 40, 37]);
    for (name, layout) in [
        ("MacBook", macbook()),
        ("WASD", wasd),
        ("4 Keys", four),
        ("7 Keys", seven),
        ("Empty", Layout::default()),
    ] {
        presets.layouts.entry(name.into()).or_insert(layout);
    }
    // 사용자가 삭제하거나 이름을 바꾼 기본 배치를 다음 실행에 다시 추가하지 않음
    presets.builtins_installed = true;
}

fn tile(code: u16, x: i32, y: i32, w: i32, h: i32) -> Tile {
    Tile {
        code,
        x,
        y,
        w,
        h,
        style: Style::default(),
    }
}

fn row(layout: &mut Layout, mut x: i32, y: i32, codes: &[u16]) {
    for &code in codes {
        // ANSI 배열의 1/4 키 단위 폭. 각 키 오른쪽에 8단위 간격 확보
        let units = match code {
            53 | 48 | 42 => 6,
            51 => 8,
            57 => 7,
            36 | 56 => 9,
            60 => 11,
            55 | 54 | 61 => 5,
            49 => 21,
            _ => 4,
        };
        let pitch = units * 14;
        layout.tiles.push(tile(code, x, y, pitch - 8, 56));
        x += pitch;
    }
}

fn macbook() -> Layout {
    let mut layout = Layout {
        grid: false,
        ..Layout::default()
    };
    row(
        &mut layout,
        0,
        0,
        &[53, 122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111],
    );
    row(
        &mut layout,
        0,
        64,
        &[50, 18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 27, 24, 51],
    );
    row(
        &mut layout,
        0,
        128,
        &[48, 12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30, 42],
    );
    row(
        &mut layout,
        0,
        192,
        &[57, 0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39, 36],
    );
    row(
        &mut layout,
        0,
        256,
        &[56, 6, 7, 8, 9, 11, 45, 46, 43, 47, 44, 60],
    );
    row(&mut layout, 0, 320, &[63, 59, 58, 55, 49, 54, 61]);
    for (code, x, y) in [
        (123, 672, 352),
        (126, 728, 320),
        (125, 728, 352),
        (124, 784, 352),
    ] {
        layout.tiles.push(tile(code, x, y, 48, 24));
    }
    layout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_layouts_fit_without_overlap() {
        let path = std::env::temp_dir().join(format!("rskey-new-{}.json", std::process::id()));
        let (p, first) = load(&path).unwrap();
        assert!(first);
        assert_eq!(p.active, "MacBook");
        assert_eq!(p.layouts.len(), 6);
        for (name, n) in [
            ("MacBook", 77),
            ("WASD", 7),
            ("WASD + Mouse", 9),
            ("4 Keys", 4),
            ("7 Keys", 7),
            ("Empty", 0),
        ] {
            let l = &p.layouts[name];
            l.validate().unwrap();
            assert_eq!(l.tiles.len(), n);
            for (i, t) in l.tiles.iter().enumerate() {
                assert!(!labels::name(t.code).is_empty());
                assert!(
                    l.tiles[..i].iter().all(|a| a.x + a.w <= t.x
                        || t.x + t.w <= a.x
                        || a.y + a.h <= t.y
                        || t.y + t.h <= a.y),
                    "{name} {}",
                    t.code
                );
            }
        }
        let arrows: Vec<_> = p
            .current()
            .tiles
            .iter()
            .filter(|t| (123..=126).contains(&t.code))
            .collect();
        assert_eq!(arrows.len(), 4);
        assert!(arrows.iter().all(|t| t.h == 24));
        assert!(!path.exists());
    }

    #[test]
    fn mouse_upgrade_preserves_custom_names_and_deletions() {
        let mut p = Presets::default();
        install(&mut p);
        p.mouse_installed = false;
        p.layouts.remove("WASD");
        p.layouts.insert("WASD + Mouse".into(), Layout::default());
        install(&mut p);
        assert!(!p.layouts.contains_key("WASD"));
        assert!(!p.layouts["WASD + Mouse"].has_mouse());
        p.layouts.remove("WASD + Mouse");
        install(&mut p);
        assert!(!p.layouts.contains_key("WASD + Mouse"));
    }
    #[test]
    fn migration_preserves_user_layouts_and_deletions() {
        let path = std::env::temp_dir().join(format!("rskey-existing-{}.json", std::process::id()));
        let mut p = Presets::default();
        p.add("MacBook", false, false).unwrap();
        let mut value = serde_json::to_value(&p).unwrap();
        value.as_object_mut().unwrap().remove("builtins_installed");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        let (mut migrated, first) = load(&path).unwrap();
        assert!(!first);
        assert_eq!(migrated.active, p.active);
        assert_eq!(migrated.current(), p.current());
        assert!(migrated.layouts.remove("WASD").is_some());
        migrated.save(&path).unwrap();
        assert_eq!(load(&path).unwrap().0, migrated);
        std::fs::remove_file(path).unwrap();
    }
}
