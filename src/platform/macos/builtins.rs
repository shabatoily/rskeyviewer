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
    let builtins = [
        ("MacBook", macbook()),
        ("WASD", wasd),
        ("4 Keys", four),
        ("7 Keys", seven),
        ("Empty", Layout::default()),
    ];
    for (name, layout) in builtins {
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

pub(super) fn key_size(code: u16) -> (i32, i32) {
    if (123..=126).contains(&code) {
        return (48, 24);
    }
    // ANSI 배열의 1/4 키 단위 폭에서 키 사이 간격 8을 제외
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
    (units * 14 - 8, 56)
}

fn row(layout: &mut Layout, mut x: i32, y: i32, codes: &[u16]) {
    for &code in codes {
        let (w, h) = key_size(code);
        layout.tiles.push(tile(code, x, y, w, h));
        x += w + 8;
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
    let arrow_keys = [
        (123, 672, 352),
        (126, 728, 320),
        (125, 728, 352),
        (124, 784, 352),
    ];
    for (code, x, y) in arrow_keys {
        row(&mut layout, x, y, &[code]);
    }
    layout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn added_keys_match_macbook_and_remain_resizable() {
        let mut layout = Layout::default();
        for t in macbook().tiles {
            let i = layout.add_sized(t.code, key_size(t.code)).unwrap();
            let added = &layout.tiles[i];
            assert_eq!((added.w, added.h), (t.w, t.h));
            assert!(
                layout.tiles[..i]
                    .iter()
                    .all(|other| other.x + other.w <= added.x
                        || added.x + added.w <= other.x
                        || other.y + other.h <= added.y
                        || added.y + added.h <= other.y)
            );
        }
        layout.validate().unwrap();
        let space = layout.tiles.iter_mut().find(|t| t.code == 49).unwrap();
        assert_eq!((space.w, space.h), (286, 56));
        space.drag(-83, -11, true, false);
        assert_eq!((space.w, space.h), (203, 45));
        assert_eq!(key_size(49), (286, 56));
    }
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
