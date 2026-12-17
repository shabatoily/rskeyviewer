use super::*;
use crate::layout::{HEIGHT, WIDTH};
use objc2::{runtime::AnyObject, sel};
const BAR: i32 = 84;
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
        #[unsafe(method(showHistory:))]
        fn history(&self,_:&AnyObject){with_view(Viewer::show_history)}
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
                e.selected=layout.tiles.iter().rposition(|t|t.contains(x,y));
                e.drag=e.selected.map(|i|{
                    let t=&layout.tiles[i];
                    (t.clone(),x,y,x>=t.x+t.w-14&&y>=t.y+t.h-14)
                });
                v.redraw();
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
const BUTTONS: [&str; 11] = [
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
        let width = [96, 84, 60, 74, 58, 76, 88, 96, 80, 70, 116][i];
        button.setFrame(if i == 10 {
            rect(730, 44, width, 30)
        } else {
            rect(x, 8, width, 32)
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
        (ns_string!("Statistics & history"), sel!(showHistory:)),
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
        let mut s = self.state.borrow_mut();
        let State { layout, editor, .. } = &mut *s;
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
                } else if let Err(err) = layout.save(&self.path) {
                    e.message = format!("Save failed: {err}");
                    self.redraw();
                    return;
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
            b.setEnabled(!batch || i != 1);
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
    let font = NSFont::boldSystemFontOfSize(size);
    let string = NSString::from_str(value);
    // AppKit의 글꼴과 색상 속성은 각각 NSFont, NSColor 객체를 요구
    unsafe {
        let attrs = NSDictionary::<NSString, AnyObject>::from_slices(
            &[NSFontAttributeName, NSForegroundColorAttributeName],
            &[&font, color],
        );
        let dim = string.sizeWithAttributes(Some(&attrs));
        string.drawAtPoint_withAttributes(
            NSPoint::new(
                area.origin.x + (area.size.width - dim.width) * 0.5,
                area.origin.y + (area.size.height - dim.height) * 0.5,
            ),
            Some(&attrs),
        );
    }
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
        let mut s = self.state.borrow_mut();
        let now = self.start.elapsed();
        let edit = s.editor.is_some();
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
            text(hint, rect(12, 44, 708, 28), 13., &NSColor::labelColor());
            fill(
                rect(12, BAR, WIDTH, HEIGHT),
                &NSColor::underPageBackgroundColor(),
                8.,
            );
        }
        let white = NSColor::whiteColor();
        if !edit && s.layout.kps {
            if let Some(delay) = s.kps.expire(now) {
                self.schedule(now + delay)
            }
            let a = self.kps_rect();
            fill(a, &NSColor::darkGrayColor(), 6.);
            text(&format!("{} KPS", s.kps.count()), a, 13., &white);
        }
        for (i, t) in s.layout.tiles.iter().enumerate() {
            let key = &s.keys[t.code as usize];
            let selected = s.editor.as_ref().is_some_and(|e| e.selected == Some(i));
            let active = !edit
                && match key.remaining(now) {
                    None => true,
                    Some(Duration::ZERO) => false,
                    Some(delay) => {
                        self.schedule(now + delay);
                        true
                    }
                };
            let x = t.x + 12;
            let y = t.y + y0;
            let a = rect(x, y, t.w, t.h);
            if !self.canvas.needsToDrawRect(a) {
                continue;
            }
            let color = if active || selected {
                NSColor::systemBlueColor()
            } else {
                NSColor::darkGrayColor()
            };
            fill(a, &color, 7.);
            let extra = if s.layout.counts { 16 } else { 0 };
            let label = labels::name(t.code);
            let size = ((t.w - 6) as f64 / (label.chars().count() as f64 * 0.7)).clamp(9., 20.);
            text(label, rect(x, y, t.w, t.h - extra), size, &white);
            if s.layout.counts {
                text(
                    &s.session.record.count(t.code).to_string(),
                    rect(x, y + t.h - 20, t.w, 16),
                    12.,
                    &white,
                );
            }
            if selected {
                fill(rect(x + t.w - 10, y + t.h - 10, 8, 8), &white, 2.)
            }
        }
    }
}
