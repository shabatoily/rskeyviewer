use super::*;
use crate::layout::{HEIGHT, WIDTH};
use objc2::{AnyThread, runtime::AnyObject, sel};
const BAR: i32 = 56;
const PANEL_X: i32 = WIDTH + 24;
const PANEL_WIDTH: i32 = 288;
const EDIT_WIDTH: i32 = PANEL_X + PANEL_WIDTH + 12;
const EDIT_HEIGHT: i32 = HEIGHT + BAR + 12;
const SECTIONS: [(&str, i32, i32); 6] = [
    ("Keys & layout", 8, 62),
    ("Mouse", 76, 108),
    ("Counters", 190, 58),
    ("Overlay", 254, 84),
    ("Appearance", 344, 84),
    ("Presets", 434, 124),
];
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
        fn draw(&self,dirty:NSRect){with_view(|v|v.draw(dirty))}
        #[unsafe(method(editLayout:))]
        fn edit_layout(&self,_:&AnyObject){with_view(Viewer::edit)}
        #[unsafe(method(switchPreset:))]
        fn switch_preset(&self,_:&AnyObject){with_view(|v|v.preset(11))}
        #[unsafe(method(showHistory:))]
        fn history(&self,_:&AnyObject){with_view(Viewer::show_history)}
        #[unsafe(method(retryMonitoring:))]
        fn retry(&self,_:&AnyObject){
            with_view(|v|{
                v.update_mouse();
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
            let code = event.keyCode();
            if modifier_down(code, event.modifierFlags().bits() as u64) {
                self.register(code)
            }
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
            if code >= MOUSE || labels::name(code).is_empty() {
                e.message = "Unsupported key".into()
            } else {
                match layout.add_sized(code, builtins::key_size(code)) {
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
fn editor_buttons() -> [(&'static str, NSRect); 25] {
    let [
        (_, keys, _),
        (_, mouse, _),
        (_, counters, _),
        (_, overlay, _),
        (_, style, _),
        (_, presets, _),
    ] = SECTIONS;
    let panel = |x, y, w| rect(PANEL_X + x, y, w, 32);
    // 배열 인덱스는 기존 action 태그와 일치해야 함
    [
        ("Add keys", panel(8, keys + 26, 102)),
        ("Remove", panel(110, keys + 26, 94)),
        ("Grid", panel(216, keys + 26, 68)),
        ("Counts", panel(18, counters + 24, 124)),
        ("KPS", panel(154, counters + 24, 120)),
        ("On top", panel(18, overlay + 23, 124)),
        ("Clear BG", panel(154, overlay + 23, 120)),
        ("Click thru", panel(18, overlay + 49, 124)),
        ("Cancel", panel(8, EDIT_HEIGHT - 56, 136)),
        ("Done", panel(144, EDIT_HEIGHT - 56, 136)),
        ("Undo batch", rect(718, BAR - 40, 134, 32)),
        ("Switch…", panel(8, presets + 24, 272)),
        ("New", panel(8, presets + 56, 136)),
        ("Duplicate", panel(144, presets + 56, 136)),
        ("Rename", panel(8, presets + 88, 136)),
        ("Delete", panel(144, presets + 88, 136)),
        ("All keys…", panel(8, style + 22, 136)),
        ("Selected…", panel(144, style + 22, 136)),
        ("Use common", panel(8, style + 50, 272)),
        ("Left", panel(18, mouse + 22, 124)),
        ("Right", panel(154, mouse + 22, 120)),
        ("Middle", panel(18, mouse + 48, 124)),
        ("Button 4", panel(154, mouse + 48, 120)),
        ("Button 5", panel(18, mouse + 74, 124)),
        ("Show CPS", panel(154, mouse + 74, 124)),
    ]
}

type Controls = (
    Retained<NSWindow>,
    Retained<Canvas>,
    Vec<Retained<NSButton>>,
    Retained<NSStatusItem>,
);
pub(super) fn create(mtm: MainThreadMarker) -> Result<Controls, &'static str> {
    let frame = rect(0, 0, EDIT_WIDTH, EDIT_HEIGHT);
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
    let mut buttons = vec![];
    for (i, (title, frame)) in editor_buttons().into_iter().enumerate() {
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
        if (2..=7).contains(&i) || i >= 19 {
            button.setButtonType(NSButtonType::Switch)
        }
        button.setFrame(frame);
        canvas.addSubview(&button);
        buttons.push(button);
    }
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(-1.);
    let b = status.button(mtm).ok_or("Menu bar unavailable")?;
    b.setTitle(ns_string!("RS Keys"));
    // NSMenuItem은 하나의 메뉴에만 속하므로 두 진입점에 각각 생성
    let commands = || {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("rskeyviewer"));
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
        menu
    };
    status.setMenu(Some(&commands()));
    let bar = NSMenu::new(mtm);
    let app_item = NSMenuItem::new(mtm);
    app_item.setTitle(ns_string!("rskeyviewer"));
    bar.addItem(&app_item);
    app_item.setSubmenu(Some(&commands()));
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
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
            s.cps = Kps::default();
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
        if (16..=18).contains(&tag) {
            return self.style(tag);
        }
        if (11..=15).contains(&tag) {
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
            19..=23 => {
                let code = MOUSE + (tag - 19) as u16;
                if let Some(i) = layout.tiles.iter().position(|t| t.code == code) {
                    layout.tiles.remove(i);
                    e.selected = None;
                } else {
                    match layout.add(code) {
                        Ok(i) => e.selected = Some(i),
                        Err(msg) => e.message = msg.into(),
                    }
                }
            }
            24 => layout.cps = !layout.cps,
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
                if layout.tiles.is_empty() || (tag == 8 && e.first_run) {
                    *e = Editor {
                        first_run: tag == 8 && e.first_run,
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
        self.update_mouse();
        self.kps_at.set(None);
        self.pending.borrow_mut().clear();
        self.schedule();
        let s = self.state.borrow();
        let edit = s.editor.is_some();
        let batch = s.editor.as_ref().is_some_and(|e| e.batch.is_some());
        let l = &s.layout;
        let rate_width = if l.show_cps() && l.kps { 176 } else { 88 };
        let mut w = EDIT_WIDTH;
        let mut h = EDIT_HEIGHT;
        if !edit {
            w = l
                .tiles
                .iter()
                .map(|t| t.x + t.w)
                .max()
                .unwrap_or(0)
                .max(rate_width)
                + 24;
            h = l.tiles.iter().map(|t| t.y + t.h).max().unwrap_or(0)
                + 24
                + if l.kps || l.show_cps() { 28 } else { 0 };
        }
        for (i, b) in self.buttons.iter().enumerate() {
            b.setHidden(!edit || i == 10 && !batch);
            b.setEnabled(!batch || (i != 1 && i <= 10));
        }
        for (i, b) in self.buttons[19..24].iter().enumerate() {
            b.setState(l.tiles.iter().any(|t| t.code == MOUSE + i as u16) as _);
        }
        self.buttons[24].setEnabled(!batch && l.has_mouse());
        self.buttons[24].setState(l.show_cps() as _);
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
        // 편집 창을 가운데로 옮겨도 보기 복귀 시 기존 오버레이 위치 유지
        if edit && self.window.styleMask() == NSWindowStyleMask::Borderless {
            let frame = self.window.frame();
            self.overlay_top_left.set(Some(NSPoint::new(
                frame.origin.x,
                frame.origin.y + frame.size.height,
            )));
        }
        let show_kps = s.monitoring && !edit && (l.kps || l.show_cps());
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
        self.kps_view
            .setFrame(rect(w - rate_width - 12, h - 34, rate_width, 24));
        self.kps_view.setHidden(!show_kps);
        self.kps_view.setNeedsDisplay(true);
        if edit {
            self.window.makeFirstResponder(Some(&self.canvas));
        } else if let Some(point) = self.overlay_top_left.take() {
            self.window.setFrameTopLeftPoint(point);
        }
        self.redraw()
    }
}
pub(super) fn text(value: &str, area: NSRect, size: f64, color: &NSColor) {
    TextLayout::new(value, area, size, "System", color).draw(area)
}

struct TextLayout {
    string: Retained<NSAttributedString>,
    dim: NSSize,
}

impl TextLayout {
    fn new(value: &str, area: NSRect, size: f64, name: &str, color: &NSColor) -> Self {
        let string = NSString::from_str(value);
        let mut size = size.min(area.size.height * 0.8);
        loop {
            let font = if name == "System" {
                None
            } else {
                NSFont::fontWithName_size(&NSString::from_str(name), size)
            }
            .unwrap_or_else(|| NSFont::boldSystemFontOfSize(size));
            let styled = unsafe {
                let attrs = NSDictionary::<NSString, AnyObject>::from_slices(
                    &[NSFontAttributeName, NSForegroundColorAttributeName],
                    &[&font, color],
                );
                NSAttributedString::initWithString_attributes(
                    NSAttributedString::alloc(),
                    &string,
                    Some(&attrs),
                )
            };
            let dim = styled.size();
            if dim.width <= area.size.width || size <= 6. {
                return Self {
                    string: styled,
                    dim,
                };
            }
            size = (size * area.size.width / dim.width).floor().max(6.);
        }
    }
    fn draw(&self, area: NSRect) {
        self.string.drawAtPoint(NSPoint::new(
            area.origin.x + (area.size.width - self.dim.width) * 0.5,
            area.origin.y + (area.size.height - self.dim.height) * 0.5,
        ));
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
    color: Retained<NSColor>,
    name: &'static str,
    layout: TextLayout,
}

#[derive(Default)]
struct TextSlot(Option<CachedText>);

impl TextSlot {
    fn draw(
        &mut self,
        content: Content,
        area: NSRect,
        size: f64,
        color: &Retained<NSColor>,
        name: &'static str,
    ) {
        // 위치만 바뀌면 기존 문자열과 속성을 그대로 사용
        if let Some(c) = &self.0
            && c.content == content
            && c.bounds == area.size
            && c.size == size
            && c.name == name
            && c.color == *color
        {
            return c.layout.draw(area);
        }
        let layout = match content {
            Content::Label(code) => TextLayout::new(labels::name(code), area, size, name, color),
            Content::Count(n) => TextLayout::new(&n.to_string(), area, size, name, color),
        };
        layout.draw(area);
        self.0 = Some(CachedText {
            content,
            bounds: area.size,
            size,
            color: color.clone(),
            name,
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
// 키와 멀리 떨어진 KPS를 같은 레이어에서 갱신하면 중간 타일까지 다시 렌더링할 수 있음
define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    pub(super) struct KpsView;
    impl KpsView {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn movable(&self) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            with_view(|v| {
                let area = self.bounds();
                fill(area, &NSColor::darkGrayColor(), 6.);
                let l=&v.state.borrow().layout;
                if l.kps {text(&format!("{} KPS",v.displayed_kps.get()),rect(0,0,88,24),13.,&NSColor::whiteColor());}
                if l.show_cps(){text(&format!("{} CPS",v.displayed_cps.get()),rect(if l.kps{88}else{0},0,88,24),13.,&NSColor::whiteColor());}
            })
        }
    }
);
impl KpsView {
    pub(super) fn create(canvas: &Canvas) -> Retained<Self> {
        // 별도 인스턴스 필드가 없는 NSView 서브클래스
        let view: Retained<Self> =
            unsafe { objc2::msg_send![Self::alloc(canvas.mtm()),initWithFrame:rect(0,0,88,24)] };
        view.setHidden(true);
        view.setWantsLayer(true);
        canvas.addSubview(&view);
        view
    }
}
impl Viewer {
    pub(super) fn refresh_kps(&self, s: &mut State, now: Duration) {
        let cps = s.layout.show_cps();
        let show = s.monitoring && s.editor.is_none() && (s.layout.kps || cps);
        if self.kps_view.isHidden() == show {
            self.kps_view.setHidden(!show);
        }
        if !show {
            self.kps_at.set(None);
            return;
        }
        let key = if s.layout.kps {
            s.kps.expire(now)
        } else {
            None
        };
        let mouse = if cps { s.cps.expire(now) } else { None };
        self.kps_at
            .set(key.into_iter().chain(mouse).min().map(|delay| now + delay));
        if cps && self.displayed_cps.replace(s.cps.count()) != s.cps.count() {
            self.kps_view.setNeedsDisplay(true);
        }
        if s.layout.kps && self.displayed_kps.replace(s.kps.count()) != s.kps.count() {
            self.kps_view.setNeedsDisplay(true);
        }
    }
    pub(super) fn invalidate_key(&self, code: u16) {
        let s = self.state.borrow();
        if let Some(i) = s.tile_index[code as usize] {
            let t = &s.layout.tiles[i];
            self.canvas
                .setNeedsDisplayInRect(rect(12 + t.x, 12 + t.y, t.w, t.h));
        }
    }
    fn draw(&self, dirty: NSRect) {
        #[cfg(feature = "latency-check")]
        latency::FRAMES.set(latency::FRAMES.get() + 1);
        let mut s = self.state.borrow_mut();
        let now = self.start.elapsed();
        let edit = s.editor.is_some();
        self.refresh_kps(&mut s, now);
        let mut pending = self.pending.borrow_mut();
        // 부분 갱신 대상에서 빠진 키의 마지막 페이드 프레임도 예약 유지
        pending.retain(|r| !self.canvas.needsToDrawRect(r.area));
        if !edit && !s.monitoring {
            self.kps_at.set(None);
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
            fill(self.canvas.bounds(), &NSColor::windowBackgroundColor(), 0.);
            for (title, top, height) in SECTIONS {
                fill(
                    rect(PANEL_X, top, PANEL_WIDTH, height),
                    &NSColor::controlBackgroundColor(),
                    10.,
                );
                text(
                    title,
                    rect(PANEL_X, top + 2, PANEL_WIDTH, 24),
                    13.,
                    &NSColor::labelColor(),
                );
            }
            let hint = if !e.message.is_empty() {
                &e.message
            } else if e.batch.is_some() {
                "Press keys to add them, then click Finish."
            } else if e.first_run && !s.layout.tiles.is_empty() {
                "Done starts counting all displayed keys. Use Switch to choose a smaller layout."
            } else if s.layout.tiles.is_empty() {
                "Click Add keys to start. Use RS Keys in the menu bar to return here."
            } else {
                "Drag a key to move it or its lower-right corner to resize."
            };
            text(
                hint,
                rect(12, BAR - 38, 696, 28),
                13.,
                &NSColor::labelColor(),
            );
            if e.batch.is_none() {
                let a = rect(718, BAR - 39, 134, 30);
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
        let s = &mut *s;
        let mut cache = self.text_cache.borrow_mut();
        cache.resize_with(s.layout.tiles.len(), TileText::default);
        let mut preview_drawn = false;
        for (i, t) in s.layout.tiles.iter().enumerate() {
            let x = t.x + 12;
            let y = t.y + y0;
            // AppKit의 갱신 영역 밖에 있는 키는 네이티브 영역 검사 전에 제외
            if f64::from(x + t.w) <= dirty.origin.x
                || f64::from(y + t.h) <= dirty.origin.y
                || f64::from(x) >= dirty.origin.x + dirty.size.width
                || f64::from(y) >= dirty.origin.y + dirty.size.height
            {
                continue;
            }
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
            let (left, top) = (x + inset + 1, y + inset);
            let (w, h) = (t.w - 2 * inset - 2, t.h - 2 * inset);
            // 낮은 방향키는 위아래로 나누면 글자가 너무 작아지므로 좌우로 배치
            let (label, count) = if !s.layout.counts {
                (rect(left, top, w, h), None)
            } else if t.h < 40 {
                (
                    rect(left, top, w / 2, h),
                    Some(rect(left + w / 2, top, w - w / 2, h)),
                )
            } else {
                let extra = (t.h / 3).clamp(16, 56);
                (
                    rect(left, top, w, h - extra),
                    Some(rect(left, top + h - extra, w, extra)),
                )
            };
            cache[i].label.draw(
                Content::Label(t.code),
                label,
                f64::from(style.size[0].unwrap_or(20)),
                &fg,
                style.font_name(0),
            );
            if let Some(count) = count {
                cache[i].count.draw(
                    Content::Count(s.session.record.count(t.code)),
                    count,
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
