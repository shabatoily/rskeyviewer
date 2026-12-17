use crate::keys::Key;
use block2::RcBlock;
use objc2::{ClassType, MainThreadOnly, define_class, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::*;
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::*;
use objc2_foundation::*;
use std::{
    cell::{OnceCell, RefCell},
    ffi::c_void,
    ptr::NonNull,
    time::{Duration, Instant},
};

const CODES: [u16; 4] = [2, 3, 38, 40];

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

struct Viewer {
    tap: CFRetained<CFMachPort>,
    start: Instant,
    keys: RefCell<[Key; 4]>,
    labels: [Retained<NSTextField>; 4],
}
thread_local! { static VIEWER: OnceCell<Viewer> = const { OnceCell::new() }; }

impl Viewer {
    fn sync(&self) {
        for (i, code) in CODES.into_iter().enumerate() {
            let held = CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, code);
            self.keys.borrow_mut()[i].sync(held);
            self.paint(i, false);
        }
    }

    fn paint(&self, i: usize, active: bool) {
        let color = if active {
            NSColor::systemBlueColor()
        } else {
            NSColor::darkGrayColor()
        };
        self.labels[i].setBackgroundColor(Some(&color));
    }

    fn release(&self, i: usize) {
        let remaining = self.keys.borrow()[i].remaining(self.start.elapsed());
        match remaining {
            None => (),
            Some(Duration::ZERO) => self.paint(i, false),
            Some(delay) => {
                let block = RcBlock::new(move |_: NonNull<NSTimer>| {
                    VIEWER.with(|v| {
                        if let Some(view) = v.get() {
                            view.release(i)
                        }
                    });
                });
                // 메인 런 루프의 일회성 타이머이며 키 인덱스만 복사해 보관
                unsafe {
                    NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                        delay.as_secs_f64(),
                        false,
                        &block,
                    );
                }
            }
        }
    }
}

unsafe extern "C-unwind" fn on_event(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    VIEWER.with(|slot| {
        let Some(view) = slot.get() else { return };
        if matches!(
            kind,
            CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
        ) {
            CGEvent::tap_enable(&view.tap, true);
            view.sync();
            return;
        }
        // 일반 키 이벤트는 콜백이 반환될 때까지 유효
        let field = |f| CGEvent::integer_value_field(Some(unsafe { event.as_ref() }), f);
        let code = field(CGEventField::KeyboardEventKeycode);
        let Some(i) = CODES.iter().position(|&x| i64::from(x) == code) else {
            return;
        };
        let down = kind == CGEventType::KeyDown;
        let repeat = down && field(CGEventField::KeyboardEventAutorepeat) != 0;
        if view.keys.borrow_mut()[i].update(down, repeat, view.start.elapsed()) {
            if down {
                view.paint(i, true)
            } else {
                view.release(i)
            }
        }
    });
    event.as_ptr()
}

pub fn run() -> Result<(), &'static str> {
    let mtm = MainThreadMarker::new().ok_or("Main thread required")?;
    if !CGPreflightListenEventAccess() && !CGRequestListenEventAccess() {
        return Err(
            "Allow Input Monitoring in System Settings > Privacy & Security, then restart rskeyviewer.",
        );
    }
    let app = NSApplication::sharedApplication(mtm);
    // 메인 스레드에서 별도 인스턴스 필드가 없는 대리 객체를 생성
    let delegate: Retained<Delegate> = unsafe { objc2::msg_send![Delegate::class(), new] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    // 메인 런 루프에서만 실행하며 별도 사용자 포인터를 전달하지 않음
    let tap = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            (1 << CGEventType::KeyDown.0) | (1 << CGEventType::KeyUp.0),
            Some(on_event),
            std::ptr::null_mut(),
        )
    }
    .ok_or("Unable to start keyboard monitoring")?;
    let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0)
        .ok_or("Unable to create input source")?;
    let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    // 창 수명은 Rust가 관리하므로 닫을 때 AppKit의 자동 해제를 비활성화
    let window = unsafe {
        let w = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect(0., 0., 336., 92.),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            false,
        );
        w.setReleasedWhenClosed(false);
        w
    };
    window.setTitle(ns_string!("rskeyviewer"));
    window.setLevel(NSFloatingWindowLevel);
    let content = window.contentView().ok_or("Missing content view")?;
    let labels = std::array::from_fn(|i| {
        let label = NSTextField::labelWithString(&NSString::from_str(["D", "F", "J", "K"][i]), mtm);
        label.setFrame(rect(
            12. + 76. * i as f64 + if i >= 2 { 16. } else { 0. },
            18.,
            68.,
            56.,
        ));
        label.setAlignment(NSTextAlignment::Center);
        label.setFont(Some(&NSFont::boldSystemFontOfSize(40.)));
        label.setTextColor(Some(&NSColor::whiteColor()));
        label.setDrawsBackground(true);
        content.addSubview(&label);
        label
    });
    VIEWER.with(|v| {
        v.get_or_init(|| Viewer {
            tap,
            start: Instant::now(),
            keys: RefCell::default(),
            labels,
        })
        .sync()
    });
    // Core Foundation의 전역 모드 상수는 프로세스 수명 동안 유효
    CFRunLoop::main()
        .unwrap()
        .add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    window.center();
    window.makeKeyAndOrderFront(None);
    app.run();
    Ok(())
}
