use super::*;
use crate::layout::{HEIGHT, WIDTH};
use objc2::{runtime::AnyObject, sel};
const BAR: i32 = 116;
pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> NSRect {
    NSRect::new(NSPoint::new(x as _, y as _), NSSize::new(w as _, h as _))
}
define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    pub(super) struct Canvas;
    impl Canvas{
        #[unsafe(method(isFlipped))]
        fn flipped(&self)->bool{true}
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts(&self)->bool{true}
        #[unsafe(method(drawRect:))]
        fn draw(&self,_:NSRect){with_view(|v|v.draw())}
        #[unsafe(method(editLayout:))]
        fn edit_layout(&self,_:&AnyObject){with_view(Viewer::edit)}
        #[unsafe(method(switchPreset:))]
        fn switch_preset(&self,_:&AnyObject){with_view(|v|v.preset(11))}
        #[unsafe(method(showHistory:))]
        fn history(&self,_:&AnyObject){with_view(Viewer::show_history)}
        #[unsafe(method(retryMonitoring:))]
        fn retry(&self,_:&AnyObject){
            with_view(|v|{
                if !v.monitoring_ready() || !v.state.borrow().monitoring {
                    v.pause_monitoring(false);
                    v.recover_monitoring();
                    if !v.state.borrow().monitoring{
                        let alert=NSAlert::new(self.mtm());
                        alert.setMessageText(ns_string!("Input monitoring paused"));
                        alert.setInformativeText(ns_string!("Enable Input Monitoring in System Settings > Privacy & Security, then retry. If monitoring stays paused, restart rskeyviewer."));
                        alert.runModal();
                    }
                }
            })
        }
        #[unsafe(method(quitApp:))]
        fn quit(&self,_:&AnyObject){NSApplication::sharedApplication(self.mtm()).terminate(None)}
        #[unsafe(method(action:))]
        fn action(&self,sender:&NSButton){with_view(|v|v.action(sender.tag()))}
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn movable(&self)->bool{
            VIEWER.with(|slot|slot.get().is_some_and(|v|v.state.borrow().editor.is_none()))
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self,event:&NSEvent){
            let (x,y)=self.position(event);
            with_view(|v|{
                let mut s=v.state.borrow_mut();
                let State{layout,editor,..}=&mut *s;
                let Some(e)=editor else{return};
                if e.batch.is_some(){return}
                if (706..840).contains(&x)&&(-39..-9).contains(&y){
                    e.drag=None;
                    e.preview.update(true,false,v.start.elapsed());v.redraw();return
                }
                e.selected=layout.tiles.iter().rposition(|t|t.contains(x,y));
                e.drag=e.selected.map(|i|{
                    let t=&layout.tiles[i];
                    (t.clone(),x,y,x>=t.x+t.w-14&&y>=t.y+t.h-14)
                });
                v.redraw();
            })
        }
        #[unsafe(method(mouseUp:))]
        fn up(&self,_:&NSEvent){
            with_view(|v|{
                if let Some(e)=&mut v.state.borrow_mut().editor{
                    e.drag=None;
                    if e.preview.update(false,false,v.start.elapsed()){v.redraw()}
                }
            })
        }
        #[unsafe(method(mouseDragged:))]
        fn drag(&self,event:&NSEvent){
            let (x,y)=self.position(event);
            with_view(|v|{
                let mut s=v.state.borrow_mut();
                let State{layout,editor,..}=&mut *s;
                let Some(e)=editor else{return};
                if let (Some(i),Some((t,a,b,resize)))=(e.selected,&e.drag){
                    let mut tile=t.clone();
                    tile.drag(x-a,y-b,*resize,layout.grid);
                    layout.tiles[i]=tile;
                    v.redraw()
                }
            })
        }
        #[unsafe(method(keyDown:))]
        fn key(&self,event:&NSEvent){
            if !event.isARepeat(){self.register(event.keyCode())}
        }
        #[unsafe(method(flagsChanged:))]
        fn flags(&self,event:&NSEvent){
            if held(event.keyCode()){self.register(event.keyCode())}
        }
    }
);
impl Canvas {
    fn position(&self, event: &NSEvent) -> (i32, i32) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        (p.x as i32 - 12, p.y as i32 - BAR)
    }
    fn register(&self, code: u16) {
        with_view(|v| {
            let mut s = v.state.borrow_mut();
            let State { layout, editor, .. } = &mut *s;
            let Some(e) = editor else { return };
            if e.batch.is_none() {
                return;
            }
            if labels::name(code).is_empty() {
                e.message = "Unsupported key".into()
            } else {
                match layout.add(code) {
                    Ok(i) => {
                        e.selected = Some(i);
                        e.message.clear()
                    }
                    Err(msg) => {
                        e.message = msg.into();
                        e.selected = layout.tiles.iter().position(|t| t.code == code)
                    }
                }
            }
            v.redraw()
        })
    }
}
const BUTTONS: [&str; 19] = [
    "Add keys",
    "Remove",
    "Grid",
    "Counts",
    "KPS",
    "On top",
    "Clear BG",
    "Click thru",
    "Cancel",
    "Done",
    "Undo batch",
    "Switch…",
    "New",
    "Duplicate",
    "Rename",
    "Delete",
    "All keys…",
    "Selected…",
    "Use common",
];
type Controls = (
    Retained<NSWindow>,
    Retained<Canvas>,
    Vec<Retained<NSButton>>,
    Retained<NSStatusItem>,
);
pub(super) fn create(mtm: MainThreadMarker) -> Result<Controls, &'static str> {
    let frame = rect(0, 0, WIDTH + 24, HEIGHT + BAR + 12);
    // 창은 Rust가 소유하고 캔버스는 NSView의 초기화 계약을 그대로 사용
    let (window, canvas): (Retained<NSWindow>, Retained<Canvas>) = unsafe {
        let w = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            false,
        );
        w.setReleasedWhenClosed(false);
        (w, objc2::msg_send![Canvas::alloc(mtm),initWithFrame:frame])
    };
    window.setContentView(Some(&canvas));
    window.setTitle(ns_string!("rskeyviewer"));
    let mut x = 8;
    let mut buttons = vec![];
    for (i, title) in BUTTONS.iter().enumerate() {
        // action:의 인자는 해당 버튼이며 캔버스는 창과 함께 유지
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(&canvas),
                Some(sel!(action:)),
                mtm,
            )
        };
        button.setTag(i as _);
        if (2..=7).contains(&i) {
            button.setButtonType(NSButtonType::PushOnPushOff)
        }
        if i == 11 {
            x = 8;
        }
        let width = [
            96, 84, 60, 74, 58, 76, 88, 96, 80, 70, 116, 106, 68, 106, 96, 82, 112, 116, 134,
        ][i];
        button.setFrame(if i == 10 {
            rect(730, 77, width, 30)
        } else {
            rect(x, if i > 10 { 42 } else { 8 }, width, 32)
        });
        x += width;
        canvas.addSubview(&button);
        buttons.push(button);
    }
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(-1.);
    let b = status.button(mtm).ok_or("Menu bar unavailable")?;
    b.setTitle(ns_string!("RS Keys"));
    let menu = NSMenu::new(mtm);
    for (title, action) in [
        (ns_string!("Edit layout"), sel!(editLayout:)),
        (ns_string!("Switch preset…"), sel!(switchPreset:)),
        (ns_string!("Statistics & history"), sel!(showHistory:)),
        (ns_string!("Retry input monitoring"), sel!(retryMonitoring:)),
        (ns_string!("Quit"), sel!(quitApp:)),
    ] {
        // 메뉴 항목의 대상은 창과 함께 유지되는 캔버스
        unsafe {
            let item =
                menu.addItemWithTitle_action_keyEquivalent(title, Some(action), ns_string!(""));
            item.setTarget(Some(&canvas));
        }
    }
    status.setMenu(Some(&menu));
    Ok((window, canvas, buttons, status))
}
impl Viewer {
    pub(super) fn edit(&self) {
        let mut s = self.state.borrow_mut();
        if s.editor.is_none() {
            s.editor = Some(Editor {
                original: s.layout.clone(),
                ..Default::default()
            });
            s.kps = Kps::default();
            s.session.pause(self.start.elapsed());
        }
        drop(s);
        self.configure();
        self.history.refresh_live();
        self.window.center();
        NSApplication::sharedApplication(self.window.mtm()).activate();
        self.window.makeKeyAndOrderFront(None);
        self.window.makeFirstResponder(Some(&self.canvas));
    }
    fn action(&self, tag: isize) {
        if tag >= 16 {
            return self.style(tag);
        }
        if tag >= 11 {
            return self.preset(tag);
        }
        let mut s = self.state.borrow_mut();
        let State {
            layout,
            editor,
            presets,
            ..
        } = &mut *s;
        let Some(e) = editor else { return };
        e.message.clear();
        e.drag = None;
        match tag {
            0 => {
                e.batch = if e.batch.is_some() {
                    None
                } else {
                    Some(layout.tiles.len())
                };
            }
            1 => {
                if let Some(i) = e.selected.take() {
                    layout.tiles.remove(i);
                }
            }
            2 => layout.grid = !layout.grid,
            3 => layout.counts = !layout.counts,
            4 => layout.kps = !layout.kps,
            5 => layout.top = !layout.top,
            6 => layout.clear = !layout.clear,
            7 => layout.passthrough = !layout.passthrough,
            8 | 9 => {
                if tag == 8 {
                    *layout = e.original.clone()
                } else {
                    let mut next = presets.clone();
                    next.update(layout.clone());
                    if let Err(err) = next.save(&self.path) {
                        e.message = format!("Save failed: {err}");
                        self.redraw();
                        return;
                    }
                    *presets = next;
                }
                if layout.tiles.is_empty() {
                    *e = Editor {
                        original: layout.clone(),
                        ..Default::default()
                    }
                } else {
                    *editor = None;
                    s.sync(self.start.elapsed())
                }
            }
            10 => {
                if let Some(start) = e.batch.take() {
                    layout.tiles.truncate(start);
                    e.selected = None
                }
            }
            _ => return,
        }
        drop(s);
        self.configure();
        self.history.refresh_live();
    }
    pub(super) fn configure(&self) {
        self.pending.borrow_mut().clear();
        self.schedule();
        let s = self.state.borrow();
        let edit = s.editor.is_some();
        let batch = s.editor.as_ref().is_some_and(|e| e.batch.is_some());
        let l = &s.layout;
        let mut w = WIDTH + 24;
        let mut h = HEIGHT + BAR + 12;
        if !edit {
            w = l.tiles.iter().map(|t| t.x + t.w).max().unwrap_or(0).max(88) + 24;
            h = l.tiles.iter().map(|t| t.y + t.h).max().unwrap_or(0)
                + 24
                + if l.kps { 28 } else { 0 };
        }
        for (i, b) in self.buttons.iter().enumerate() {
            b.setHidden(!edit || i == 10 && !batch);
            b.setEnabled(!batch || (i != 1 && i <= 10));
        }
        self.buttons[0].setTitle(if batch {
            ns_string!("Finish")
        } else {
            ns_string!("Add keys")
        });
        for (b, on) in
            self.buttons[2..8]
                .iter()
                .zip([l.grid, l.counts, l.kps, l.top, l.clear, l.passthrough])
        {
            b.setState(on as _);
        }
        if edit {
            self.window.setTitle(&NSString::from_str(&format!(
                "rskeyviewer · {}",
                s.presets.active
            )))
        }
        let clear = l.clear && !edit;
        let pass = l.passthrough && !edit;
        let top = l.top && !edit;
        drop(s);
        self.window.setIgnoresMouseEvents(pass);
        self.window.setMovableByWindowBackground(!edit);
        self.window.setLevel(if top {
            NSFloatingWindowLevel
        } else {
            NSNormalWindowLevel
        });
        self.window.setOpaque(!clear);
        self.window.setHasShadow(!clear);
        let background = if clear {
            NSColor::clearColor()
        } else {
            NSColor::windowBackgroundColor()
        };
        self.window.setBackgroundColor(Some(&background));
        self.window.setStyleMask(if edit {
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable
        } else {
            NSWindowStyleMask::Borderless
        });
        self.window.setContentSize(NSSize::new(w as _, h as _));
        if edit {
            self.window.makeFirstResponder(Some(&self.canvas));
        }
        self.redraw()
    }
}
pub(super) fn text(value: &str, area: NSRect, size: f64, color: &NSColor) {
    TextLayout::new(value, area, size, "System").draw(area, color)
}

struct TextLayout {
    string: Retained<NSString>,
    font: Retained<NSFont>,
    dim: NSSize,
}

impl TextLayout {
    fn new(value: &str, area: NSRect, size: f64, name: &str) -> Self {
        let string = NSString::from_str(value);
        let mut size = size.min(area.size.height * 0.8);
        loop {
            let font = if name == "System" {
                None
            } else {
                NSFont::fontWithName_size(&NSString::from_str(name), size)
            }
            .unwrap_or_else(|| NSFont::boldSystemFontOfSize(size));
            let dim = unsafe {
                let attrs = NSDictionary::<NSString, AnyObject>::from_slices(
                    &[NSFontAttributeName],
                    &[&font],
                );
                string.sizeWithAttributes(Some(&attrs))
            };
            if dim.width <= area.size.width || size <= 6. {
                return Self { string, font, dim };
            }
            size = (size * area.size.width / dim.width).floor().max(6.);
        }
    }
    fn draw(&self, area: NSRect, color: &NSColor) {
        unsafe {
            let attrs = NSDictionary::<NSString, AnyObject>::from_slices(
                &[NSFontAttributeName, NSForegroundColorAttributeName],
                &[&self.font, color],
            );
            self.string.drawAtPoint_withAttributes(
                NSPoint::new(
                    area.origin.x + (area.size.width - self.dim.width) * 0.5,
                    area.origin.y + (area.size.height - self.dim.height) * 0.5,
                ),
                Some(&attrs),
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Content {
    Label(u16),
    Count(u64),
}

struct CachedText {
    content: Content,
    bounds: NSSize,
    size: f64,
    name: String,
    layout: TextLayout,
}

#[derive(Default)]
struct TextSlot(Option<CachedText>);

impl TextSlot {
    fn draw(&mut self, content: Content, area: NSRect, size: f64, color: &NSColor, name: &str) {
        // 페이드 색상과 위치는 글자 크기에 영향을 주지 않음
        if let Some(c) = &self.0
            && c.content == content
            && c.bounds == area.size
            && c.size == size
            && c.name == name
        {
            return c.layout.draw(area, color);
        }
        let layout = match content {
            Content::Label(code) => TextLayout::new(labels::name(code), area, size, name),
            Content::Count(n) => TextLayout::new(&n.to_string(), area, size, name),
        };
        layout.draw(area, color);
        self.0 = Some(CachedText {
            content,
            bounds: area.size,
            size,
            name: name.into(),
            layout,
        });
    }
}

#[derive(Default)]
pub(super) struct TileText {
    label: TextSlot,
    count: TextSlot,
}

pub(super) fn fill(area: NSRect, color: &NSColor, r: f64) {
    color.setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, r, r).fill();
}
impl Viewer {
    fn kps_rect(&self) -> NSRect {
        let b = self.canvas.bounds().size;
        rect(b.width as i32 - 100, b.height as i32 - 34, 88, 24)
    }
    pub(super) fn invalidate_key(&self, code: u16, down: bool) {
        let s = self.state.borrow();
        if let Some(t) = s.layout.tiles.iter().find(|t| t.code == code) {
            self.canvas
                .setNeedsDisplayInRect(rect(12 + t.x, 12 + t.y, t.w, t.h));
        }
        if down && s.layout.kps {
            self.canvas.setNeedsDisplayInRect(self.kps_rect());
        }
    }
    fn draw(&self) {
        #[cfg(feature = "latency-check")]
        latency::FRAMES.set(latency::FRAMES.get() + 1);
        let mut s = self.state.borrow_mut();
        let now = self.start.elapsed();
        let edit = s.editor.is_some();
        let mut pending = self.pending.borrow_mut();
        // 부분 갱신 대상에서 빠진 키의 마지막 페이드 프레임도 예약 유지
        pending.retain(|r| !self.canvas.needsToDrawRect(r.area));
        if !edit && !s.monitoring {
            pending.clear();
            drop(pending);
            self.schedule();
            let a = self.canvas.bounds();
            fill(a, &NSColor::darkGrayColor(), 6.);
            text("Paused · RS Paused → Retry", a, 14., &NSColor::whiteColor());
            return;
        }
        let y0 = if edit { BAR } else { 12 };
        if let Some(e) = &s.editor {
            let hint = if !e.message.is_empty() {
                &e.message
            } else if e.batch.is_some() {
                "Press keys to add them, then click Finish."
            } else if s.layout.tiles.is_empty() {
                "Click Add keys to start. Use RS Keys in the menu bar to return here."
            } else {
                "Drag to move • Drag the corner to resize • RS Keys in the menu bar opens this editor"
            };
            text(hint, rect(12, 78, 696, 28), 13., &NSColor::labelColor());
            if e.batch.is_none() {
                let a = rect(718, 77, 134, 30);
                fill(a, &NSColor::controlBackgroundColor(), 7.);
                text("Hold to preview", a, 13., &NSColor::labelColor());
            }
            fill(
                rect(12, BAR, WIDTH, HEIGHT),
                &NSColor::underPageBackgroundColor(),
                8.,
            );
        }
        let white = NSColor::whiteColor();
        if !edit && s.layout.kps && self.canvas.needsToDrawRect(self.kps_rect()) {
            if let Some(delay) = s.kps.expire(now) {
                pending.push(Refresh {
                    at: now + delay,
                    area: self.kps_rect(),
                    fading: false,
                })
            }
            let a = self.kps_rect();
            fill(a, &NSColor::darkGrayColor(), 6.);
            text(&format!("{} KPS", s.kps.count()), a, 13., &white);
        }
        let s = &mut *s;
        let mut cache = self.text_cache.borrow_mut();
        cache.resize_with(s.layout.tiles.len(), TileText::default);
        let mut preview_drawn = false;
        for (i, t) in s.layout.tiles.iter().enumerate() {
            let x = t.x + 12;
            let y = t.y + y0;
            let a = rect(x, y, t.w, t.h);
            if !self.canvas.needsToDrawRect(a) {
                continue;
            }
            let key = &s.keys[t.code as usize];
            let selected = s.editor.as_ref().is_some_and(|e| e.selected == Some(i));
            let source = s.editor.as_ref().map_or(key, |e| &e.preview);
            let fade = t.style.fade_ms.or(s.layout.style.fade_ms).unwrap_or(0);
            let (amount, next) = source.intensity(now, fade);
            if let Some(delay) = next {
                pending.push(Refresh {
                    at: now + delay,
                    area: a,
                    fading: amount < 1.,
                })
            }
            let style = t.style.resolve(&s.layout.style);
            let fg = appearance::blend(style.foreground, amount);
            let width = style.width.map(|v| f64::from(v.unwrap_or_default()));
            let inset = (width[0] * (1. - amount) + width[1] * amount).round() as i32;
            if inset > 0 {
                fill(a, &appearance::blend(style.border, amount), 7.)
            }
            fill(
                rect(x + inset, y + inset, t.w - inset * 2, t.h - inset * 2),
                &appearance::blend(style.background, amount),
                (7 - inset) as f64,
            );
            let extra = if s.layout.counts {
                (t.h / 3).clamp(16, 56)
            } else {
                0
            };
            let area = |top, height| rect(x + inset + 1, top, t.w - 2 * inset - 2, height);
            cache[i].label.draw(
                Content::Label(t.code),
                area(y + inset, t.h - extra - 2 * inset),
                f64::from(style.size[0].unwrap_or(20)),
                &fg,
                style.font_name(0),
            );
            if s.layout.counts {
                cache[i].count.draw(
                    Content::Count(s.session.record.count(t.code)),
                    area(y + t.h - extra - inset, extra),
                    f64::from(style.size[1].unwrap_or(12)),
                    &fg,
                    style.font_name(1),
                );
            }
            if selected {
                fill(rect(x, y, t.w, 3), &NSColor::systemOrangeColor(), 1.);
                fill(rect(x + t.w - 10, y + t.h - 10, 8, 8), &white, 2.)
            }
            if edit {
                preview_drawn = true
            } else {
                s.keys[t.code as usize].drawn(now)
            }
        }
        drop(pending);
        self.schedule();
        if preview_drawn && let Some(e) = &mut s.editor {
            e.preview.drawn(now)
        }
    }
}
