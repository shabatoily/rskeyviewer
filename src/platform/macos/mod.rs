mod labels;
mod ui;
use crate::{
    keys::{Key, Kps},
    layout::{Layout, Tile},
};
use block2::RcBlock;
use objc2::{ClassType, MainThreadOnly, define_class, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::*;
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::*;
use objc2_foundation::*;
use std::{
    cell::{Cell, OnceCell, RefCell},
    ffi::c_void,
    path::PathBuf,
    ptr::NonNull,
    time::{Duration, Instant},
};
use ui::Canvas;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn close(&self, _: &NSApplication) -> bool {
            true
        }
    }
);

#[derive(Default)]
struct Editor {
    original: Layout,
    selected: Option<usize>,
    batch: Option<usize>,
    drag: Option<(Tile, i32, i32, bool)>,
    message: String,
}
struct State {
    layout: Layout,
    editor: Option<Editor>,
    keys: [Key; 128],
    kps: Kps,
}
impl State {
    fn sync(&mut self) {
        self.kps = Kps::default();
        for t in &self.layout.tiles {
            self.keys[t.code as usize].sync(held(t.code));
        }
    }
    fn input(&mut self, code: u16, down: bool, now: Duration) -> bool {
        if self.editor.is_some() || !self.layout.tiles.iter().any(|t| t.code == code) {
            return false;
        }
        if !self.keys[code as usize].update(down, false, now) {
            return false;
        }
        if down {
            self.kps.push(now)
        }
        true
    }
}
struct Viewer {
    tap: CFRetained<CFMachPort>,
    start: Instant,
    state: RefCell<State>,
    window: Retained<NSWindow>,
    canvas: Retained<Canvas>,
    buttons: Vec<Retained<NSButton>>,
    timer: Cell<Option<Duration>>,
    path: PathBuf,
}
thread_local! {static VIEWER:OnceCell<Viewer>=const{OnceCell::new()};}
fn with_view(f: impl FnOnce(&Viewer)) {
    VIEWER.with(|slot| {
        if let Some(v) = slot.get() {
            f(v)
        }
    })
}
fn held(code: u16) -> bool {
    CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, code)
}
impl Viewer {
    fn redraw(&self) {
        self.canvas.setNeedsDisplay(true)
    }
    fn schedule(&self, deadline: Duration) {
        if self.timer.get().is_some_and(|old| old <= deadline) {
            return;
        }
        self.timer.set(Some(deadline));
        let block = RcBlock::new(move |_: NonNull<NSTimer>| {
            with_view(|v| {
                if v.timer.get() == Some(deadline) {
                    v.timer.set(None);
                    v.redraw();
                }
            })
        });
        // 메인 런 루프의 일회성 타이머에 만료 시각만 복사
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                deadline.saturating_sub(self.start.elapsed()).as_secs_f64(),
                false,
                &block,
            );
        }
    }
}
unsafe extern "C-unwind" fn on_event(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    with_view(|v| {
        if matches!(
            kind,
            CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
        ) {
            CGEvent::tap_enable(&v.tap, true);
            v.state.borrow_mut().sync();
            v.redraw();
            return;
        }
        if v.state.borrow().editor.is_some() {
            return;
        }
        //  일반 키 이벤트는 콜백이 반환될 때까지 유효
        let field = |f| CGEvent::integer_value_field(Some(unsafe { event.as_ref() }), f);
        let Ok(code) = u16::try_from(field(CGEventField::KeyboardEventKeycode)) else {
            return;
        };
        if kind == CGEventType::KeyDown && field(CGEventField::KeyboardEventAutorepeat) != 0 {
            return;
        }
        let down = if kind == CGEventType::FlagsChanged {
            held(code)
        } else {
            kind == CGEventType::KeyDown
        };
        if v.state.borrow_mut().input(code, down, v.start.elapsed()) {
            v.invalidate_key(code, down)
        }
    });
    event.as_ptr()
}

pub fn run() -> Result<(), &'static str> {
    let mtm = MainThreadMarker::new().ok_or("Main thread required")?;
    let path = PathBuf::from(std::env::var_os("HOME").ok_or("Missing home directory")?)
        .join("Library/Application Support/rskeyviewer/settings.json");
    let layout = Layout::load(&path)
        .map_err(|_| "Unable to read settings.json. Original settings preserved.")?;
    if !CGPreflightListenEventAccess() && !CGRequestListenEventAccess() {
        return Err(
            "Allow Input Monitoring in System Settings > Privacy & Security, then restart rskeyviewer.",
        );
    }
    let app = NSApplication::sharedApplication(mtm);
    // 메인 스레드에서 인스턴스 필드가 없는 대리 객체 생성
    let delegate: Retained<Delegate> = unsafe { objc2::msg_send![Delegate::class(), new] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    // 메인 런 루프에서만 실행하며 사용자 포인터를 전달하지 않음
    let tap = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            (1 << CGEventType::KeyDown.0)
                | (1 << CGEventType::KeyUp.0)
                | (1 << CGEventType::FlagsChanged.0),
            Some(on_event),
            std::ptr::null_mut(),
        )
    }
    .ok_or("Unable to start keyboard monitoring")?;
    let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0)
        .ok_or("Unable to create input source")?;
    let (window, canvas, buttons, status) = ui::create(mtm)?;
    let empty = layout.tiles.is_empty();
    let state = State {
        layout,
        editor: None,
        keys: std::array::from_fn(|_| Key::default()),
        kps: Kps::default(),
    };
    VIEWER.with(|slot| {
        let v = slot.get_or_init(|| Viewer {
            tap,
            start: Instant::now(),
            state: RefCell::new(state),
            window,
            canvas,
            buttons,
            timer: Cell::new(None),
            path,
        });
        if empty {
            v.edit()
        } else {
            v.state.borrow_mut().sync();
            v.configure()
        }
        v.window.center();
        v.window.makeKeyAndOrderFront(None);
    });
    // 전역 모드 상수는 프로세스 수명 동안 유효
    CFRunLoop::main()
        .unwrap()
        .add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    app.run();
    drop(status);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_new_registered_presses_count_outside_editor() {
        let mut s = State {
            layout: Layout::default(),
            editor: None,
            keys: std::array::from_fn(|_| Key::default()),
            kps: Kps::default(),
        };
        s.layout.add(2).unwrap();
        s.layout.kps = false;
        let now = Duration::ZERO;
        assert!(!s.input(3, true, now));
        assert!(s.input(2, true, now));
        assert!(!s.input(2, true, now));
        assert!(s.input(2, false, now));
        s.editor = Some(Editor::default());
        assert!(!s.input(2, true, now));
        assert_eq!(s.keys[2].count, 1);
        assert_eq!(s.kps.count(), 1);
    }
    #[test]
    fn distinct_physical_labels() {
        for (left, right) in [(56, 60), (54, 55), (58, 61), (59, 62), (18, 83), (36, 76)] {
            assert_ne!(labels::name(left), labels::name(right));
        }
    }
}
