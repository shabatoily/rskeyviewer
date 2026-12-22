use super::ui::rect;
use super::*;
use crate::presets::{FADES, FONTS};

fn prompt(mtm: MainThreadMarker, title: &str, initial: &str) -> Option<String> {
    let a = NSAlert::new(mtm);
    a.setMessageText(&NSString::from_str(title));
    let field = NSTextField::initWithFrame(mtm.alloc(), rect(0, 0, 280, 26));
    field.setStringValue(&NSString::from_str(initial));
    a.setAccessoryView(Some(&field));
    a.addButtonWithTitle(&NSString::from_str(tr().common.save));
    a.addButtonWithTitle(&NSString::from_str(tr().common.cancel));
    a.window().setInitialFirstResponder(Some(&field));
    (a.runModal() == 1000).then(|| field.stringValue().to_string())
}
fn popup(
    mtm: MainThreadMarker,
    values: impl IntoIterator<Item = String>,
    selected: &str,
    frame: NSRect,
) -> Retained<NSPopUpButton> {
    let b = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), frame, false);
    for name in values {
        b.addItemWithTitle(&NSString::from_str(&name))
    }
    b.selectItemWithTitle(&NSString::from_str(selected));
    b
}
impl Viewer {
    fn pending_changes(&self) -> Option<Presets> {
        let s = self.state.borrow();
        let mut next = s.presets.clone();
        if s.layout == *next.current() {
            return Some(next);
        }
        let draft = s.layout.clone();
        drop(s);
        let a = NSAlert::new(self.window.mtm());
        a.setMessageText(&NSString::from_str(tr().preset.save_changes));
        let choices = [
            tr().common.save,
            tr().preset.discard,
            tr().preset.keep_editing,
        ];
        for title in choices {
            a.addButtonWithTitle(&NSString::from_str(title));
        }
        match a.runModal() {
            1000 => next.update(draft),
            1001 => (),
            _ => return None,
        }
        Some(next)
    }
    pub(super) fn prepare_quit(&self) -> bool {
        if self.history.busy.get() {
            return false;
        }
        let Some(next) = self.pending_changes() else {
            return false;
        };
        if next != self.state.borrow().presets {
            if let Err(e) = next.save(&self.path) {
                log::error!("Failed to save settings on quit: {e}");
                self.message(&tr().common.save_failed(e));
                return false;
            }
            self.state.borrow_mut().presets = next;
        }
        true
    }
    pub(super) fn preset(&self, tag: isize) {
        let mtm = self.window.mtm();
        if self.history.busy.get() {
            return;
        }
        let Some(mut next) = self.pending_changes() else {
            return;
        };
        let rename = tag == 14;
        match tag {
            11 => {
                let a = NSAlert::new(mtm);
                a.setMessageText(&NSString::from_str(tr().preset.switch_title));
                let b = popup(
                    mtm,
                    next.layouts.keys().cloned(),
                    &next.active,
                    rect(0, 0, 280, 30),
                );
                a.setAccessoryView(Some(&b));
                a.addButtonWithTitle(&NSString::from_str(tr().preset.switch));
                a.addButtonWithTitle(&NSString::from_str(tr().common.cancel));
                if a.runModal() != 1000 {
                    return;
                }
                let name = b.titleOfSelectedItem().unwrap().to_string();
                if name == next.active {
                    return;
                }
                next.active = name;
            }
            12..=14 => {
                let title = match tag {
                    12 => tr().preset.new,
                    13 => tr().preset.duplicate,
                    _ => tr().preset.rename,
                };
                let Some(name) = prompt(mtm, title, if rename { &next.active } else { "" }) else {
                    return;
                };
                if let Err(err) = next.add(&name, tag == 13, rename) {
                    self.message(err);
                    return;
                }
            }
            15 => {
                if !self.confirm(&tr().preset.confirm_delete(&next.active)) {
                    return;
                }
                next.delete()
            }
            _ => return,
        }
        self.apply_presets(next, !rename)
    }
    fn message(&self, msg: &str) {
        if let Some(e) = &mut self.state.borrow_mut().editor {
            e.message = msg.into()
        }
        self.redraw()
    }
    fn apply_presets(&self, next: Presets, switch: bool) {
        let path = self.path.clone();
        let mut state = self.state.borrow_mut();
        let from_view = state.editor.is_none();
        if from_view {
            state.session.pause(self.start.elapsed());
            state.editor = Some(Editor {
                original: state.layout.clone(),
                ..Default::default()
            });
        }
        let record = (switch && state.session.record.total() > 0)
            .then(|| std::mem::take(&mut state.session.record));
        drop(state);
        self.window.setIgnoresMouseEvents(true);
        self.message(tr().preset.saving);
        self.job(
            move || {
                let saved = next.save_transition(&path, record.as_ref());
                Ok((record, next, saved))
            },
            move |v, result| {
                v.window.setIgnoresMouseEvents(false);
                let (record, next, saved) = result.unwrap();
                if let Err(e) = saved {
                    log::error!("Failed to save preset changes: {e}");
                    if let Some(r) = record {
                        v.state.borrow_mut().session.record = r
                    }
                    if from_view {
                        v.edit()
                    }
                    v.message(&tr().common.save_failed(e));
                    return;
                }
                let mut s = v.state.borrow_mut();
                log::info!("Preset changes saved (switched={switch})");
                s.layout = next.current().clone();
                s.editor = Some(Editor {
                    original: s.layout.clone(),
                    ..Default::default()
                });
                if from_view && !s.layout.tiles.is_empty() {
                    s.editor = None
                }
                s.presets = next;
                s.session.record.preset = s.presets.active.clone();
                drop(s);
                if switch {
                    v.restart();
                    if from_view {
                        v.state.borrow_mut().sync(v.start.elapsed());
                    }
                    if record.is_some() {
                        v.reload()
                    }
                }
                if from_view && v.state.borrow().layout.tiles.is_empty() {
                    v.edit()
                } else {
                    v.configure()
                }
                v.history.refresh_live();
            },
        );
    }
}

fn rgb(value: u32) -> Retained<NSColor> {
    let channel = |shift: u32| ((value >> shift) & 255) as f64 / 255.;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.)
}
pub(super) fn blend(pair: [Option<u32>; 2], amount: f64) -> Retained<NSColor> {
    let [a, b] = pair.map(|c| c.unwrap_or_default());
    if amount == 0. || a == b {
        return rgb(a);
    }
    if amount == 1. {
        return rgb(b);
    }
    let channel = |shift: u32| {
        (((a >> shift) & 255) as f64 * (1. - amount) + ((b >> shift) & 255) as f64 * amount) / 255.
    };
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.)
}
fn value(w: &NSColorWell) -> Option<u32> {
    let c = w
        .color()
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let byte = |v: f64| (v * 255.).round() as u32;
    Some(byte(c.redComponent()) << 16 | byte(c.greenComponent()) << 8 | byte(c.blueComponent()))
}
fn style_dialog(mtm: MainThreadMarker, mut style: Style, title: &str) -> Option<Style> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    let form = NSView::initWithFrame(mtm.alloc(), rect(0, 0, 422, 260));
    let label = |s: &str, x, y, w| {
        let l = NSTextField::labelWithString(&NSString::from_str(s), mtm);
        l.setFrame(rect(x, y, w, 20));
        form.addSubview(&l)
    };
    let column_headers = [
        (tr().style.fill, 105),
        (tr().style.text, 177),
        (tr().style.border, 249),
        (tr().style.width, 329),
    ];
    for (s, x) in column_headers {
        label(s, x, 232, 72)
    }
    let mut wells = Vec::new();
    let mut widths = Vec::new();
    let mut fonts = Vec::new();
    let mut sizes = Vec::new();
    let numbers = |start: u8, end: u8, default: u8, x, y| {
        let menu = popup(
            mtm,
            (start..=end).map(|i| i.to_string()),
            &default.to_string(),
            rect(x, y, 84, 28),
        );
        form.addSubview(&menu);
        menu
    };
    let colors = [style.background, style.foreground, style.border];
    let states = [tr().style.normal, tr().style.pressed];
    for (i, state) in states.into_iter().enumerate() {
        let y = 194 - 38 * i as i32;
        label(state, 0, y, 96);
        for (j, pair) in colors.iter().enumerate() {
            let well =
                NSColorWell::initWithFrame(mtm.alloc(), rect(100 + 72 * j as i32, y - 3, 60, 30));
            well.setColor(&rgb(pair[i]?));
            form.addSubview(&well);
            wells.push(well)
        }
        widths.push(numbers(0, 6, style.width[i]?, 325, y - 5));
    }
    let font_labels = [tr().style.key_font, tr().style.count_font];
    for (i, title) in font_labels.into_iter().enumerate() {
        let y = 102 - 38 * i as i32;
        label(title, 0, y, 96);
        let font = popup(
            mtm,
            FONTS.into_iter().map(String::from),
            style.font_name(i),
            rect(98, y - 5, 212, 28),
        );
        form.addSubview(&font);
        fonts.push(font);
        sizes.push(numbers(8, 48, style.size[i]?, 325, y - 5));
    }
    label(tr().style.fade, 0, 12, 158);
    let fade = popup(
        mtm,
        FADES.into_iter().map(|n| n.to_string()),
        &style.fade_ms?.to_string(),
        rect(165, 8, 112, 28),
    );
    form.addSubview(&fade);
    label(tr().style.fade_off, 288, 12, 100);
    alert.setAccessoryView(Some(&form));
    alert.addButtonWithTitle(&NSString::from_str(tr().style.apply));
    alert.addButtonWithTitle(&NSString::from_str(tr().common.cancel));
    let panel = NSColorPanel::sharedColorPanel(mtm);
    let modal = panel.worksWhenModal();
    panel.setWorksWhenModal(true);
    let ok = alert.runModal() == 1000;
    panel.orderOut(None);
    panel.setWorksWhenModal(modal);
    for w in &wells {
        w.deactivate()
    }
    if !ok {
        return None;
    }
    for i in 0..2 {
        style.background[i] = Some(value(&wells[3 * i])?);
        style.foreground[i] = Some(value(&wells[3 * i + 1])?);
        style.border[i] = Some(value(&wells[3 * i + 2])?);
        style.width[i] = Some(widths[i].indexOfSelectedItem() as u8);
        style.font[i] = Some(fonts[i].indexOfSelectedItem() as u8);
        style.size[i] = Some(8 + sizes[i].indexOfSelectedItem() as u8)
    }
    style.fade_ms = Some(fade.titleOfSelectedItem()?.to_string().parse().ok()?);
    Some(style)
}
impl Viewer {
    pub(super) fn style(&self, tag: isize) {
        let s = self.state.borrow();
        let Some(e) = &s.editor else { return };
        let target = if tag == 16 {
            None
        } else {
            let Some(i) = e.selected else {
                drop(s);
                self.message(tr().style.select_key);
                return;
            };
            Some(i)
        };
        let base = s.layout.style;
        let (initial, title) = if let Some(i) = target {
            let t = &s.layout.tiles[i];
            (
                t.style.resolve(&base),
                tr().style.key_title(labels::name(t.code)),
            )
        } else {
            (base, tr().style.common.to_owned())
        };
        drop(s);
        let style = if tag == 18 {
            Style::default()
        } else {
            let Some(result) = style_dialog(self.window.mtm(), initial, &title) else {
                return;
            };
            if target.is_some() {
                result.differences(&base)
            } else {
                result
            }
        };
        let mut s = self.state.borrow_mut();
        if let Some(i) = target {
            s.layout.tiles[i].style = style
        } else {
            s.layout.style = style
        }
        if let Some(e) = &mut s.editor {
            e.message.clear()
        }
        drop(s);
        self.redraw()
    }
}
