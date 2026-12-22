mod appearance;
mod builtins;
#[cfg(feature = "latency-check")]
mod fade_probe;
mod history;
mod labels;
#[cfg(any(test, feature = "latency-check"))]
mod latency;
mod mouse;
mod render;
mod ui;

use crate::{
    keys::{Key, Kps},
    layout::{INPUTS, Layout, MOUSE, Tile},
    messages::tr,
    presets::{Presets, Style},
    stats::Session,
    storage,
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
    impl Delegate {
        #[unsafe(method(willSleep:))]
        fn sleep(&self,_:&NSNotification){with_view(|v|v.pause_monitoring(true))}
        #[unsafe(method(didWake:))]
        fn wake(&self,_:&NSNotification){with_view(Viewer::recover_monitoring)}
    }
    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowShouldClose:))]
        fn should_close(&self, _: &NSWindow) -> bool {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
            false
        }
    }
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self,_:&NSNotification){
            with_view(|v|{
                if !v.state.borrow().sleeping && (!v.state.borrow().monitoring || !v.monitoring_ready()){
                    v.pause_monitoring(false);
                    v.recover_monitoring();
                }
            })
        }
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            log::info!("Application terminating");
            log::logger().flush();
        }
        #[unsafe(method(applicationShouldTerminate:))]
        fn terminate(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            let mut reply = NSApplicationTerminateReply::TerminateNow;
            with_view(|v| {
                reply = if v.defer_quit(){NSApplicationTerminateReply::TerminateLater}else if v.prepare_quit() {
                    v.finish(true)
                } else {
                    NSApplicationTerminateReply::TerminateCancel
                }
            });
            reply
        }
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn close(&self, _: &NSApplication) -> bool {
            true
        }
    }
);

#[derive(Default)]
struct Editor {
    first_run: bool,
    preview: Key,
    original: Layout,
    selected: Option<usize>,
    batch: Option<usize>,
    drag: Option<(Tile, i32, i32, bool)>,
    message: String,
}
struct State {
    monitoring: bool,
    sleeping: bool,
    presets: Presets,
    layout: Layout,
    editor: Option<Editor>,
    keys: [Key; INPUTS],
    tile_index: [Option<usize>; INPUTS],
    kps: Kps,
    cps: Kps,
    session: Session,
}
impl State {
    fn new(presets: Presets) -> Self {
        Self {
            monitoring: true,
            sleeping: false,
            layout: presets.current().clone(),
            presets,
            editor: None,
            tile_index: [None; INPUTS],
            keys: std::array::from_fn(|_| Key::default()),
            kps: Kps::default(),
            cps: Kps::default(),
            session: Session::default(),
        }
    }

    fn resume(&mut self, now: Duration) {
        // 편집 종료·프리셋 전환·감지 재개 시 재구성. 집계 종료 후에도 키 강조에 사용
        self.tile_index.fill(None);
        for (i, t) in self.layout.tiles.iter().enumerate() {
            self.tile_index[t.code as usize] = Some(i);
        }
        self.session.record.preset.clone_from(&self.presets.active);
        if self.monitoring
            && self.editor.is_none()
            && !self.layout.tiles.is_empty()
            && !self.session.stopped
        {
            for t in &self.layout.tiles {
                self.session.record.register(t.code)
            }
            self.session.resume(now);
        }
    }
    fn interrupt(&mut self, now: Duration) {
        self.monitoring = false;
        self.session.pause(now);
        self.kps = Kps::default();
        self.cps = Kps::default();
        for key in &mut self.keys {
            key.sync(false)
        }
    }
    fn recover(&mut self, now: Duration, ready: bool, held: impl Fn(u16) -> bool) {
        if ready {
            self.monitoring = true;
            self.sync_with(now, held)
        }
    }
    fn sync(&mut self, now: Duration) {
        self.sync_with(now, held)
    }
    fn sync_with(&mut self, now: Duration, held: impl Fn(u16) -> bool) {
        if !self.monitoring {
            return;
        }
        self.resume(now);
        self.kps = Kps::default();
        self.cps = Kps::default();
        for t in &self.layout.tiles {
            self.keys[t.code as usize].sync(held(t.code));
        }
    }
    fn input(&mut self, code: u16, down: bool, now: Duration) -> bool {
        if !self.monitoring
            || self.editor.is_some()
            || self
                .tile_index
                .get(code as usize)
                .is_none_or(Option::is_none)
        {
            return false;
        }
        if !self.keys[code as usize].update(down, false, now) {
            return false;
        }
        if down && self.session.press(code, now) {
            if code >= MOUSE {
                self.cps.push(now)
            } else {
                self.kps.push(now)
            }
        }
        true
    }
}
struct Refresh {
    at: Duration,
    area: NSRect,
    fading: bool,
}

struct Viewer {
    mouse_tap: RefCell<Option<CFRetained<CFMachPort>>>,
    tap: Option<CFRetained<CFMachPort>>,
    status: Retained<NSStatusItem>,
    start: Instant,
    state: RefCell<State>,
    window: Retained<NSWindow>,
    canvas: Retained<Canvas>,
    overlay_top_left: Cell<Option<NSPoint>>,
    buttons: Vec<Retained<NSButton>>,
    kps_at: Cell<Option<Duration>>,
    kps_view: Retained<ui::KpsView>,
    displayed_kps: render::Rate,
    displayed_cps: render::Rate,
    timer: RefCell<Option<(Duration, Retained<NSTimer>)>>,
    pending: RefCell<Vec<Refresh>>,
    dirty_keys: RefCell<Vec<u16>>,
    last_input_log: Cell<Option<Duration>>,
    tile_cache: RefCell<Vec<Option<render::TileCache>>>,
    path: PathBuf,
    history: history::History,
}
thread_local! {static VIEWER:OnceCell<Viewer>=const{OnceCell::new()};}
fn with_view(f: impl FnOnce(&Viewer)) {
    VIEWER.with(|slot| {
        if let Some(v) = slot.get() {
            f(v)
        }
    })
}
// IOLLEvent.h의 NX_DEVICE*KEYMASK. 공통 플래그는 양쪽 중 하나만 눌려도 유지됨.
fn modifier_masks(code: u16) -> Option<(u64, u64, CGEventFlags)> {
    let (left, l, r, common) = match code {
        56 | 60 => (56, 0x02, 0x04, CGEventFlags::MaskShift),
        59 | 62 => (59, 0x01, 0x2000, CGEventFlags::MaskControl),
        58 | 61 => (58, 0x20, 0x40, CGEventFlags::MaskAlternate),
        55 | 54 => (55, 0x08, 0x10, CGEventFlags::MaskCommand),
        _ => return None,
    };
    Some((if code == left { l } else { r }, l | r, common))
}

fn modifier_down(code: u16, flags: u64) -> bool {
    let Some((side, pair, common)) = modifier_masks(code) else {
        return held(code);
    };
    // 좌우 비트가 없는 이벤트에서만 변경된 키의 공통 플래그 사용
    if flags & pair == 0 {
        flags & common.bits() != 0
    } else {
        flags & side != 0
    }
}

fn held(code: u16) -> bool {
    if code >= MOUSE {
        return CGEventSource::button_state(
            CGEventSourceStateID::CombinedSessionState,
            CGMouseButton((code - MOUSE).into()),
        );
    }
    if let Some((side, pair, common)) = modifier_masks(code) {
        let flags = CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState);
        // 복귀 시에는 변경된 키 정보가 없으므로 공통 플래그만으로 양쪽을 누름 처리하지 않음
        if flags.bits() & pair != 0 || !flags.contains(common) {
            return flags.bits() & side != 0;
        }
    }
    CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, code)
}
impl Viewer {
    fn install(
        mtm: MainThreadMarker,
        tap: Option<CFRetained<CFMachPort>>,
        path: PathBuf,
        presets: Presets,
    ) -> Result<(), &'static str> {
        let (window, canvas, buttons, status) = ui::create(mtm)?;
        let kps_view = ui::KpsView::create(&canvas);
        let v = Self {
            tap,
            mouse_tap: RefCell::default(),
            status,
            start: Instant::now(),
            state: RefCell::new(State::new(presets)),
            window,
            canvas,
            buttons,
            overlay_top_left: Cell::new(None),
            timer: RefCell::default(),
            kps_at: Cell::new(None),
            kps_view,
            displayed_kps: render::Rate::default(),
            displayed_cps: render::Rate::default(),
            pending: RefCell::default(),
            dirty_keys: RefCell::default(),
            last_input_log: Cell::new(None),
            tile_cache: RefCell::default(),
            path,
            history: history::History::default(),
        };
        VIEWER.with(|slot| slot.set(v).map_err(|_| tr().error.already_initialized))
    }
    fn monitoring_ready(&self) -> bool {
        self.tap.as_ref().is_some_and(|tap| {
            tap.is_valid() && CGEvent::tap_is_enabled(tap) && CGPreflightListenEventAccess()
        })
    }
    fn pause_monitoring(&self, sleep: bool) {
        log::info!("Monitoring paused (sleep={sleep})");
        let mut s = self.state.borrow_mut();
        s.sleeping |= sleep;
        s.interrupt(self.start.elapsed());
        drop(s);
        self.redraw();
        self.history.refresh_live();
    }
    fn recover_monitoring(&self) {
        if let Some(tap) = &self.tap
            && tap.is_valid()
            && CGPreflightListenEventAccess()
        {
            CGEvent::tap_enable(tap, true);
        }
        let ready = self.monitoring_ready();
        if ready {
            log::info!("Monitoring resumed");
        } else {
            log::error!("Failed to resume input monitoring");
        }
        let mut s = self.state.borrow_mut();
        s.sleeping = false;
        s.recover(self.start.elapsed(), ready, held);
        drop(s);
        if let Some(button) = self.status.button(self.window.mtm()) {
            button.setTitle(&NSString::from_str(if ready {
                tr().menu.active
            } else {
                tr().menu.paused
            }));
        }
        self.update_mouse();
        self.redraw();
        self.history.refresh_live();
    }
    fn redraw(&self) {
        self.canvas.setNeedsDisplay(true)
    }
    fn schedule(&self) {
        let next = self
            .pending
            .borrow()
            .iter()
            .map(|r| r.at)
            .chain(self.kps_at.get())
            .min();
        let mut timer = self.timer.borrow_mut();
        if timer.as_ref().map(|t| t.0) == next {
            return;
        }
        if let Some((_, old)) = timer.take() {
            old.invalidate();
        }
        let Some(deadline) = next else { return };
        let block = RcBlock::new(move |_: NonNull<NSTimer>| {
            with_view(|v| {
                v.timer.borrow_mut().take();
                let now = v.start.elapsed();
                if v.kps_at.get().is_some_and(|at| at <= now) {
                    v.refresh_kps(&mut v.state.borrow_mut(), now);
                }
                // KPS만 만료된 경우에는 다음 애니메이션 프레임을 앞당기지 않음
                let mut pending = v.pending.borrow_mut();
                if pending.iter().any(|r| r.at <= now) {
                    #[cfg(not(feature = "latency-check"))]
                    let merge = true;
                    #[cfg(feature = "latency-check")]
                    let merge = fade_probe::MODE.get() != fade_probe::Mode::Reduced;
                    pending.retain(|r| {
                        // 진행 중인 페이드는 같은 프레임에 모으고 최소 강조 시간과 KPS 만료는 보존
                        if r.at <= now || (merge && r.fading) {
                            v.canvas.setNeedsDisplayInRect(r.area);
                            return false;
                        }
                        true
                    });
                }
                drop(pending);
                v.schedule();
            })
        });
        // 일회성 타이머를 메인 런 루프에서만 등록하고 교체
        let handle = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                deadline.saturating_sub(self.start.elapsed()).as_secs_f64(),
                false,
                &block,
            )
        };
        *timer = Some((deadline, handle));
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
            v.pause_monitoring(false);
            // 비활성화 콜백이 반환된 후 탭 상태와 권한을 다시 확인
            dispatch2::DispatchQueue::main().exec_async(|| {
                with_view(|v| {
                    if !v.state.borrow().sleeping {
                        v.recover_monitoring()
                    }
                })
            });
            return;
        }
        if v.state.borrow().editor.is_some() {
            return;
        }
        // 입력 이벤트는 콜백이 반환될 때까지 유효
        let input_event = Some(unsafe { event.as_ref() });
        let field = |f| CGEvent::integer_value_field(input_event, f);
        let (code, down) = if matches!(
            kind,
            CGEventType::KeyDown | CGEventType::KeyUp | CGEventType::FlagsChanged
        ) {
            let Ok(code) = u16::try_from(field(CGEventField::KeyboardEventKeycode)) else {
                return;
            };
            if code >= MOUSE
                || (kind == CGEventType::KeyDown
                    && field(CGEventField::KeyboardEventAutorepeat) != 0)
            {
                return;
            }
            (
                code,
                if kind == CGEventType::FlagsChanged {
                    modifier_down(code, CGEvent::flags(input_event).bits())
                } else {
                    kind == CGEventType::KeyDown
                },
            )
        } else if let Some(input) = mouse::button(kind, field(CGEventField::MouseEventButtonNumber))
        {
            input
        } else {
            return;
        };
        #[cfg(feature = "latency-check")]
        latency::mark(0);
        let changed = v.state.borrow_mut().input(code, down, v.start.elapsed());
        #[cfg(feature = "latency-check")]
        latency::mark(1);
        if changed {
            v.queue_key(code);
            #[cfg(feature = "latency-check")]
            latency::mark(2);
            if down {
                v.schedule_checkpoint(60.);
                v.history.input_changed()
            }
        }
    });
    event.as_ptr()
}

pub fn run() -> Result<(), &'static str> {
    crate::messages::init(
        NSLocale::preferredLanguages()
            .iter()
            .map(|lang| lang.to_string()),
    );
    let mtm = MainThreadMarker::new().ok_or(tr().error.main_thread)?;
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--check-latency")
    {
        #[cfg(feature = "latency-check")]
        return latency::run(mtm);
        #[cfg(not(feature = "latency-check"))]
        return Err("Rebuild with --features latency-check");
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or(tr().error.home)?);
    let _logger = crate::logging::init(&home);
    log::info!("Starting rskeyviewer {}", env!("CARGO_PKG_VERSION"));
    let path = home.join("Library/Application Support/rskeyviewer/settings.json");
    launch(mtm, path).inspect_err(|error| log::error!("Startup failed: {error}"))
}

fn launch(mtm: MainThreadMarker, path: PathBuf) -> Result<(), &'static str> {
    let (presets, first_run) = builtins::load(&path).map_err(|_| tr().error.read_settings)?;
    if !CGPreflightListenEventAccess() && !CGRequestListenEventAccess() {
        return Err(tr().error.allow_input);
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
    .ok_or(tr().error.keyboard_monitor)?;
    let source =
        CFMachPort::new_run_loop_source(None, Some(&tap), 0).ok_or(tr().error.input_source)?;
    Viewer::install(mtm, Some(tap), path, presets)?;
    with_view(|v| {
        v.window
            .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        if first_run {
            let mut s = v.state.borrow_mut();
            s.editor = Some(Editor {
                first_run: true,
                original: s.layout.clone(),
                ..Default::default()
            });
            drop(s);
            v.edit()
        } else if v.state.borrow().layout.tiles.is_empty() {
            v.edit()
        } else {
            v.state.borrow_mut().sync(v.start.elapsed());
            v.configure()
        }
        v.window.center();
        v.window.makeKeyAndOrderFront(None);
    });
    // 전역 모드 상수는 프로세스 수명 동안 유효
    CFRunLoop::main()
        .unwrap()
        .add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    let notifications = NSWorkspace::sharedWorkspace().notificationCenter();
    // 대리 객체는 메인 런 루프가 끝날 때까지 유효하며 두 메서드는 알림 하나를 수신
    unsafe {
        notifications.addObserver_selector_name_object(
            &delegate,
            objc2::sel!(willSleep:),
            Some(NSWorkspaceWillSleepNotification),
            None,
        );
        notifications.addObserver_selector_name_object(
            &delegate,
            objc2::sel!(didWake:),
            Some(NSWorkspaceDidWakeNotification),
            None,
        );
    }
    log::info!("Keyboard monitoring started (first_run={first_run})");
    app.run();

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_new_registered_presses_count_outside_editor() {
        let mut s = State::new(Presets::default());
        s.layout.add(2).unwrap();
        s.layout.kps = false;
        let now = Duration::ZERO;
        s.resume(now);
        assert!(!s.input(3, true, now));
        assert!(s.input(2, true, now));
        assert!(!s.input(2, true, now));
        assert!(s.input(2, false, now));
        s.editor = Some(Editor::default());
        assert!(!s.input(2, true, now));
        assert_eq!(s.session.record.count(2), 1);
        assert_eq!(s.kps.count(), 1);
    }
    #[test]
    fn tile_lookup_tracks_edits_even_when_session_stopped() {
        let mut s = State::new(Presets::default());
        s.layout.add(2).unwrap();
        s.layout.add(3).unwrap();
        s.resume(Duration::ZERO);
        assert_eq!(s.tile_index[3], Some(1));
        s.session.pause(Duration::ZERO);
        s.session.stopped = true;
        s.layout.tiles.remove(0);
        s.sync_with(Duration::ZERO, |_| false);
        assert_eq!(s.tile_index[3], Some(0));
        assert!(!s.input(2, true, Duration::ZERO));
        assert!(!s.input(u16::MAX, true, Duration::ZERO));
        assert!(s.input(3, true, Duration::ZERO));
        assert_eq!(s.session.record.total(), 0);
    }
    #[test]
    fn failed_recovery_stays_paused_and_held_key_is_not_recounted() {
        let ms = Duration::from_millis;
        let mut s = State::new(Presets::default());
        s.layout.add(2).unwrap();
        s.resume(ms(0));
        assert!(s.input(2, true, ms(50)));
        s.interrupt(ms(100));
        s.recover(ms(300), false, |_| true);
        s.sync_with(ms(400), |_| true);
        assert_eq!(s.kps.count(), 0);
        assert_eq!(s.keys[2].intensity(ms(500), 1000), (0., None));
        assert!(!s.input(2, true, ms(500)));
        assert_eq!(s.session.elapsed(ms(900)), ms(100));
        s.recover(ms(1100), true, |_| true);
        assert!(!s.input(2, true, ms(1110)));
        assert!(s.input(2, false, ms(1120)));
        assert!(s.input(2, true, ms(1130)));
        assert_eq!(s.session.record.total(), 2);
        assert_eq!(s.session.elapsed(ms(1200)), ms(200));
        s.interrupt(ms(1200));
        s.editor = Some(Editor::default());
        s.recover(ms(1300), true, |_| false);
        assert_eq!(s.session.elapsed(ms(1500)), ms(200));
    }
    #[test]
    fn modifier_press_release_and_overlap() {
        for (left, right, l, r, common) in [
            (56, 60, 2, 4, 1 << 17),
            (59, 62, 1, 8192, 1 << 18),
            (58, 61, 32, 64, 1 << 19),
            (55, 54, 8, 16, 1 << 20),
        ] {
            for (a, b, x, y) in [(left, right, l, r), (right, left, r, l)] {
                let mut s = State::new(Presets::default());
                s.layout.add(a).unwrap();
                s.layout.add(b).unwrap();
                s.resume(Duration::ZERO);
                for (i, (code, flags, down)) in [
                    (a, common | x, true),
                    (a, 0, false),
                    (a, common | x, true),
                    (b, common | x | y, true),
                    (a, common | y, false),
                    (b, 0, false),
                    (b, common, true),
                    (b, 0, false),
                ]
                .into_iter()
                .enumerate()
                {
                    let now = Duration::from_millis(i as u64 * 100);
                    let pressed = modifier_down(code, flags);
                    assert_eq!(pressed, down);
                    assert!(s.input(code, pressed, now));
                    s.keys[code as usize].drawn(now);
                    if i == 4 {
                        assert_eq!(s.keys[b as usize].remaining(now), None);
                    }
                }
                for code in [a, b] {
                    assert_eq!(s.session.record.count(code), 2);
                    assert_eq!(
                        s.keys[code as usize].intensity(Duration::from_secs(1), 150),
                        (0., None)
                    );
                }
            }
        }
    }
    #[test]
    fn distinct_physical_labels() {
        for (left, right) in [(56, 60), (54, 55), (58, 61), (59, 62), (18, 83), (36, 76)] {
            assert_ne!(labels::name(left), labels::name(right));
        }
    }

    #[test]
    #[ignore = "release latency measurement"]
    fn input_during_history_read() {
        use std::hint::black_box;
        let dir = std::env::temp_dir().join(format!("rskey-perf-{}", std::process::id()));
        let mut archive = Session::default();
        archive.resume(Duration::ZERO);
        for sec in 0..3600 {
            for code in [2, 3, 38, 40] {
                archive.press(code, Duration::from_secs(sec));
            }
        }
        archive.pause(Duration::from_secs(3600));
        let path = storage::save(&dir, &archive.record).unwrap();
        let mut s = State::new(Presets::default());
        s.layout.add(2).unwrap();
        s.resume(Duration::ZERO);
        std::thread::scope(|scope| {
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
            let b = barrier.clone();
            let file = &path;
            scope.spawn(move || {
                b.wait();
                for _ in 0..30 {
                    let r = storage::read(file).unwrap();
                    assert_eq!(r.counts(false).frequency(0, 3600)[0].1, 3600);
                }
            });
            let mut samples = Vec::with_capacity(100_000);
            barrier.wait();
            for n in 0..100_000 {
                let start = Instant::now();
                assert!(black_box(s.input(2, n % 2 == 0, Duration::from_millis(n))));
                samples.push(start.elapsed());
            }
            latency::check("State::input during history reads", &mut samples);
            assert_eq!(s.session.record.total(), 50_000);
        });
        std::fs::remove_file(dir.join("history.redb")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
