use super::*;

fn p99(samples: &mut [Duration]) -> Duration {
    samples.sort_unstable();
    samples[(samples.len() * 99).div_ceil(100) - 1]
}
pub(super) fn check(label: &str, samples: &mut [Duration]) {
    let measured = p99(samples);
    println!("{label} p99 {measured:?}");
    assert!(
        measured <= Duration::from_micros(100),
        "{label} exceeded 100 us: {measured:?}"
    );
}

#[cfg(feature = "latency-check")]
pub(super) fn run(mtm: MainThreadMarker) -> Result<(), &'static str> {
    let app = NSApplication::sharedApplication(mtm);
    let mut args = std::env::args().skip(2);
    let mode = args.next().unwrap_or_default();
    let mut args = args.peekable();
    if matches!(mode.as_str(), "normal" | "heavy") {
        let probe = match args.peek().map(String::as_str) {
            Some("batch") => fade_probe::Mode::Batch,
            Some("standard") => fade_probe::Mode::Standard,
            Some("reduced") => fade_probe::Mode::Reduced,
            Some("reuse") => fade_probe::Mode::Reuse,
            Some("layers") => fade_probe::Mode::Layers,
            _ => fade_probe::Mode::Off,
        };
        if probe != fade_probe::Mode::Off {
            args.next();
            fade_probe::MODE.set(probe);
        }
    }
    let comparison = match args.peek().map(String::as_str) {
        Some("visible" | "hidden" | "viewer")
            if matches!(mode.as_str(), "normal" | "heavy")
                && fade_probe::MODE.get() == fade_probe::Mode::Off =>
        {
            args.next()
        }
        _ => None,
    };
    let quick = match args.next().as_deref() {
        None => false,
        Some("--quick") => true,
        _ => return Err("Expected --quick"),
    };
    if args.next().is_some() {
        return Err("Unexpected benchmark argument");
    }
    let mut presets = Presets::default();
    if mode == "history" {
        return check_history(mtm, &app, presets);
    }
    let rate = match mode.as_str() {
        "" | "macbook" => None,
        "heavy" => Some(100),
        "normal" | "four" | "mouse" => Some(10),
        _ => return Err("Unknown benchmark scenario"),
    };
    if !mode.is_empty() {
        builtins::install(&mut presets);
        presets.active = match mode.as_str() {
            "mouse" => "WASD + Mouse",
            "four" => "4 Keys",
            _ => "MacBook",
        }
        .into();
        assert_eq!(
            presets.current().tiles.len(),
            match mode.as_str() {
                "mouse" => 9,
                "four" => 4,
                _ => 77,
            }
        );
    }
    let mut layout = Layout::default();
    let codes = if mode == "mouse" {
        [13, 0, MOUSE, MOUSE + 1]
    } else {
        [2, 3, 38, 40]
    };
    let mut events = Vec::new();
    for down in [true, false] {
        for code in codes {
            if code >= MOUSE {
                let kind = match (code == MOUSE, down) {
                    (true, true) => CGEventType::LeftMouseDown,
                    (true, false) => CGEventType::LeftMouseUp,
                    (false, true) => CGEventType::RightMouseDown,
                    (false, false) => CGEventType::RightMouseUp,
                };
                let event = CGEvent::new_mouse_event(
                    None,
                    kind,
                    NSPoint::new(0., 0.),
                    CGMouseButton((code - MOUSE).into()),
                )
                .ok_or("Cannot create mouse event")?;
                events.push((kind, event));
                continue;
            }
            if down && mode.is_empty() {
                layout.add(code)?;
            }
            let kind = if down {
                CGEventType::KeyDown
            } else {
                CGEventType::KeyUp
            };
            let event = CGEvent::new_keyboard_event(None, code, down)
                .ok_or("Cannot create keyboard event")?;
            events.push((kind, event));
        }
    }
    if mode.is_empty() {
        presets.update(layout);
    }
    Viewer::install(mtm, None, PathBuf::new(), presets)?;
    if mode == "mouse" {
        with_view(|v| {
            let original = v.state.borrow().layout.clone();
            v.state.borrow_mut().editor = Some(Editor {
                original: original.clone(),
                ..Default::default()
            });
            v.configure();
            // 메인 스레드에서 살아 있는 캔버스를 대상으로 편집 버튼 액션 호출
            let click = |i: usize| unsafe { v.buttons[i].performClick(None) };
            // 좌우 버튼 해제, 보조 버튼 등록, 선택 삭제 후 취소 복원 확인
            for i in [19, 20] {
                click(i);
            }
            assert!(!v.buttons[24].isEnabled());
            for i in [21, 22, 23] {
                click(i);
            }
            assert!(v.buttons[24].isEnabled());
            click(1);
            assert_eq!(v.buttons[23].state(), 0);
            click(8);
            assert_eq!(v.state.borrow().layout, original);
            assert!(v.mouse_tap.borrow().is_none());
        });
    }
    if let Some(rate) = rate {
        return measure_load(
            &app,
            rate,
            quick,
            codes,
            comparison.as_deref(),
            move |index| {
                let (kind, event) = &events[index];
                // 합성 이벤트는 앱 내부 콜백에만 전달하며 시스템 입력 큐에는 게시하지 않음
                unsafe {
                    let callback = if codes[index % 4] >= MOUSE {
                        mouse::on_mouse
                    } else {
                        on_event
                    };
                    callback(
                        std::ptr::null_mut(),
                        *kind,
                        NonNull::from(&**event),
                        std::ptr::null_mut(),
                    );
                }
            },
        );
    }
    fade_probe::MODE.set(fade_probe::Mode::Sync);
    with_view(|v| {
        v.configure();
        v.window.orderFront(None);
        v.window.display();
        for fade in [0, 150] {
            {
                let mut s = v.state.borrow_mut();
                s.layout.style.fade_ms = Some(fade);
                s.session = Session::default();
                s.kps = Kps::default();
                s.resume(v.start.elapsed());
            }
            let mut callbacks = Vec::with_capacity(8000);
            let mut draws = Vec::with_capacity(2000);
            for _ in 0..1000 {
                objc2::rc::autoreleasepool(|_| {
                    for group in events.as_chunks::<4>().0 {
                        for (kind, event) in group {
                            let start = Instant::now();
                            // 소유 중인 합성 이벤트를 콜백에 직접 전달하며 시스템에는 게시하지 않음
                            unsafe {
                                on_event(
                                    std::ptr::null_mut(),
                                    *kind,
                                    NonNull::from(&**event),
                                    std::ptr::null_mut(),
                                );
                            }
                            callbacks.push(start.elapsed());
                        }
                        assert_eq!(v.dirty_keys.borrow().as_slice(), codes);
                        let before = FRAMES.get();
                        let start = Instant::now();
                        v.flush_keys();
                        v.canvas.displayIfNeeded();
                        draws.push(start.elapsed());
                        assert!(
                            FRAMES.get() > before,
                            "No draw; presses={}",
                            v.state.borrow().session.record.total()
                        );
                    }
                });
            }
            for code in [2, 3, 38, 40] {
                assert_eq!(v.state.borrow().session.record.count(code), 1000)
            }
            let draw = p99(&mut draws);
            println!("fade={fade}ms, 4-key AppKit draw p99 {draw:?}");
            if mode == "macbook" {
                println!(
                    "LATENCY {fade} {} {}",
                    p99(&mut callbacks).as_nanos(),
                    draw.as_nanos()
                );
            }
            check("Callback through enqueue", &mut callbacks);
        }
        v.window.orderOut(None);
    });
    Ok(())
}
#[cfg(feature = "latency-check")]
thread_local! {pub(super) static FRAMES:Cell<u64>=const{Cell::new(0)};}

#[test]
fn accepts_budget_at_percentile_boundary() {
    let mut samples = [Duration::from_micros(100); 100];
    samples[0] = Duration::from_millis(1);
    check("boundary", &mut samples);
}
#[test]
#[should_panic(expected = "exceeded 100 us")]
fn fails_over_budget() {
    let mut samples = [Duration::ZERO; 100];
    samples[..2].fill(Duration::from_micros(101));
    check("regression", &mut samples);
}

#[cfg(feature = "latency-check")]
fn measure_load(
    app: &NSApplication,
    rate: usize,
    quick: bool,
    codes: [u16; 4],
    comparison: Option<&str>,
    send: impl Fn(usize) + 'static,
) -> Result<(), &'static str> {
    let hidden = matches!(comparison, Some("hidden" | "viewer"));
    let viewer = comparison == Some("viewer");
    let probe = fade_probe::MODE.get() != fade_probe::Mode::Off;
    let idle_secs = if probe {
        3.
    } else if comparison.is_some() {
        1.
    } else if quick {
        2.
    } else if rate == 100 {
        60.
    } else {
        3.
    };
    let phase_len = rate
        * if probe {
            if quick { 1 } else { 4 }
        } else if comparison.is_some() {
            6
        } else if quick {
            2
        } else if rate == 100 {
            30
        } else {
            15
        };
    with_view(|v| {
        if hidden {
            let mut s = v.state.borrow_mut();
            s.layout.counts = false;
            s.layout.kps = false;
            s.session.stopped = viewer;
        }
        v.configure();
        v.window.setIgnoresMouseEvents(true);
        v.window.setLevel(NSNormalWindowLevel);
        v.state.borrow_mut().resume(v.start.elapsed());
        fade_probe::install(v, codes);
        v.window.orderFront(None);
        v.window.display();
    });
    let callbacks = RefCell::new(Vec::with_capacity(if probe { phase_len * 6 } else { 0 }));
    let stages = RefCell::new(Vec::with_capacity(callbacks.borrow().capacity()));
    let step = Cell::new(0usize);
    let baseline = Cell::new(None::<(Instant, u64, u64)>);
    let compare = comparison.is_some();
    let load = RcBlock::new(move |timer: NonNull<NSTimer>| {
        with_view(|v| {
            let i = step.get();
            if compare && i.is_multiple_of(phase_len) {
                let now = Instant::now();
                let cpu = process_time();
                let frames = FRAMES.get();
                if let Some((start, previous, first)) = baseline.replace(Some((now, cpu, frames))) {
                    let seconds = now.duration_since(start).as_secs_f64();
                    println!(
                        "SAMPLE {} {:.6} {:.6} {}",
                        if i == phase_len { 0 } else { 150 },
                        seconds,
                        (cpu - previous) as f64 / 1e7 / seconds,
                        frames - first
                    );
                }
                if i == 2 * phase_len {
                    unsafe {
                        timer.as_ref().invalidate();
                    }
                    let s = v.state.borrow();
                    assert_eq!(s.session.record.total(), if viewer { 0 } else { i as u64 });
                    assert_eq!(s.kps.count() == 0, viewer);
                    assert_eq!(v.kps_view.isHidden(), hidden);
                    assert!(frames > 0);
                    println!("TOTAL {}", s.session.record.total());
                    std::process::exit(0);
                }
            }
            if probe && i == 0 {
                v.state.borrow_mut().layout.style.fade_ms = Some(150);
                baseline.set(Some((Instant::now(), process_time(), FRAMES.get())));
                println!("LOAD 0 frames={}", FRAMES.get());
            } else if !probe && (i == 0 || i == phase_len) {
                v.state.borrow_mut().layout.style.fade_ms = Some(if i == 0 { 0 } else { 150 });
                println!("LOAD {i} frames={}", FRAMES.get());
            }
            // 같은 키의 두 번째 누름은 집계에서 제외되고, 뒤쪽 네 이벤트는 뗌에 해당
            let key = i % 4;
            if matches!(
                fade_probe::MODE.get(),
                fade_probe::Mode::Standard | fade_probe::Mode::Batch
            ) {
                PRESSES.with_borrow_mut(|p| p.push((codes[key], Instant::now())));
            }
            for index in [key, key, key + 4] {
                let start = probe.then(Instant::now);
                send(index);
                if let Some(start) = start {
                    let end = Instant::now();
                    callbacks.borrow_mut().push(end - start);
                    let [Some(decoded), Some(updated), invalidated] = MARKS.take() else {
                        panic!("Incomplete callback timing");
                    };
                    // 중복 누름은 갱신 요청을 건너뛰므로 해당 구간을 0으로 기록
                    let invalidated = invalidated.unwrap_or(updated);
                    stages.borrow_mut().push([
                        decoded - start,
                        updated - decoded,
                        invalidated - updated,
                        end - invalidated,
                    ]);
                }
            }
            if fade_probe::MODE.get() == fade_probe::Mode::Batch {
                // 같은 턴의 누름·중복 누름·해제는 갱신 대상 한 건으로 합침
                let keys = v.dirty_keys.borrow();
                assert_eq!(keys.iter().filter(|&&code| code == codes[key]).count(), 1);
            }
            step.set(i + 1);
            if compare {
                return;
            }
            if (i + 1).is_multiple_of(rate * 5) || i + 1 == phase_len * 2 {
                let s = v.state.borrow();
                println!(
                    "PROGRESS {} frames={} count={} kps={}",
                    i + 1,
                    FRAMES.get(),
                    s.session.record.total(),
                    s.kps.count()
                );
                assert_eq!(s.session.record.total(), (i + 1) as u64);
                if s.layout.has_mouse() {
                    assert!(v.displayed_cps.get() > 0);
                    println!(
                        "MOUSE clicks={} cps={}",
                        s.session.record.counts(true).total(),
                        s.cps.count()
                    );
                }
                assert!(!v.kps_view.isHidden() && v.displayed_kps.get() > 0);
            }
            if i + 1 == phase_len * 2 {
                if probe {
                    let (started, cpu, frames) = baseline.get().unwrap();
                    let seconds = started.elapsed().as_secs_f64();
                    println!(
                        "STOP {:.6} {:.6} {} {}",
                        seconds,
                        (process_time() - cpu) as f64 / 1e7 / seconds,
                        FRAMES.get() - frames,
                        p99(&mut callbacks.borrow_mut()).as_nanos()
                    );
                    report_stages(&stages.borrow());
                }
                // 현재 실행 중인 반복 타이머를 중지한 뒤 마지막 KPS 만료까지 대기
                unsafe {
                    timer.as_ref().invalidate();
                }
                let end = RcBlock::new(move |_: NonNull<NSTimer>| {
                    with_view(|v| {
                        let s = v.state.borrow();
                        fade_probe::verify();
                        assert!(v.dirty_keys.borrow().is_empty());
                        if matches!(
                            fade_probe::MODE.get(),
                            fade_probe::Mode::Standard | fade_probe::Mode::Batch
                        ) {
                            HIGHLIGHTS.with_borrow_mut(|samples| {
                                assert_eq!(samples.len(), phase_len * 2);
                                let high = p99(samples);
                                println!(
                                    "HIGHLIGHT {} {} {}",
                                    samples[samples.len() / 2].as_nanos(),
                                    high.as_nanos(),
                                    samples.last().unwrap().as_nanos()
                                );
                            });
                        }
                        let counts = codes.map(|code| s.session.record.count(code));
                        assert_eq!(counts, [(phase_len / 2) as u64; 4]);
                        assert_eq!(s.kps.count(), 0);
                        assert_eq!(s.cps.count(), 0);
                        assert_eq!(v.displayed_cps.get(), 0);
                        assert_eq!(v.displayed_kps.get(), 0);
                        assert!(
                            v.timer.borrow().is_none()
                                && v.kps_at.get().is_none()
                                && v.pending.borrow().is_empty()
                        );
                        println!(
                            "END frames={} total={} kps=0 counts={counts:?}",
                            FRAMES.get(),
                            s.session.record.total()
                        );
                        std::process::exit(0);
                    })
                });
                unsafe {
                    NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                        if quick || probe { 1.5 } else { 3. },
                        false,
                        &end,
                    );
                }
            }
        })
    });
    let idle = RcBlock::new(move |_: NonNull<NSTimer>| {
        let frames = FRAMES.get();
        println!("IDLE frames={frames}");
        let load = load.clone();
        let start = RcBlock::new(move |_: NonNull<NSTimer>| {
            println!(
                "IDLE_DONE frames={} delta={}",
                FRAMES.get(),
                FRAMES.get() - frames
            );
            unsafe {
                NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                    1. / rate as f64,
                    true,
                    &load,
                );
            }
        });
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(idle_secs, false, &start);
        }
    });
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            if quick || probe { 0.5 } else { 2. },
            false,
            &idle,
        );
    }
    app.run();
    Err("Benchmark interrupted")
}

#[cfg(feature = "latency-check")]
fn process_time() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock_id: i32) -> u64;
    }
    // macOS _time.h의 CLOCK_PROCESS_CPUTIME_ID로 프로세스 전체 CPU 시간 측정
    unsafe { clock_gettime_nsec_np(12) }
}

#[test]
#[ignore = "release viewer comparison"]
fn viewer_input_cost() {
    use std::hint::black_box;
    // 렌더링과 OS 호출을 제외한 입력 경로만 비교. 100 KPS로 한 시간에 해당하는 합성 시각 사용
    const PRESSES: u64 = 360_000;
    let mut presets = Presets::default();
    builtins::install(&mut presets);
    presets.active = "MacBook".into();
    for run in 0..10 {
        for stopped in [run % 2 == 0, run % 2 != 0] {
            let mut s = State::new(presets.clone());
            s.session.stopped = stopped;
            s.layout.kps = false;
            s.layout.counts = false;
            s.resume(Duration::ZERO);
            let start = Instant::now();
            for i in 0..PRESSES {
                let code = [2, 3, 38, 40][i as usize % 4];
                let now = Duration::from_millis(i * 10);
                for down in [true, true, false] {
                    black_box(s.input(black_box(code), down, now));
                }
            }
            let ns = start.elapsed().as_nanos() as f64 / PRESSES as f64;
            s.session.pause(Duration::from_secs(3600));
            assert_eq!(s.session.record.total(), if stopped { 0 } else { PRESSES });
            let bytes = if stopped {
                0
            } else {
                serde_json::to_vec(&s.session.record).unwrap().len()
            };
            let mode = if stopped { "viewer" } else { "hidden" };
            println!("INPUT {},{mode},{ns:.3},{bytes}", run + 1);
        }
    }
}

#[cfg(feature = "latency-check")]
fn check_history(
    mtm: MainThreadMarker,
    app: &NSApplication,
    mut presets: Presets,
) -> Result<(), &'static str> {
    use std::fs;
    let root = std::env::temp_dir().join(format!("rskey-timer-{}", std::process::id()));
    fs::create_dir(&root).map_err(|_| "Cannot create history test directory")?;
    let dir = root.join("sessions");
    builtins::install(&mut presets);
    presets.active = "WASD + Mouse".into();
    Viewer::install(mtm, None, root.join("settings.json"), presets)?;
    with_view(|v| {
        let mut s = v.state.borrow_mut();
        let now = v.start.elapsed();
        s.resume(now);
        for code in [13, MOUSE] {
            assert!(s.input(code, true, now));
            assert!(s.input(code, false, now));
        }
        drop(s);
        v.schedule_checkpoint(60.);
    });
    let phase = Cell::new(false);
    let check = RcBlock::new(move |_: NonNull<NSTimer>| {
        with_view(|v| {
            assert!(
                v.start.elapsed() < Duration::from_secs(80),
                "History timer timed out"
            );
            if v.history.busy.get() {
                return;
            }
            if !phase.get() {
                if v.state.borrow().session.record.saved.is_none() {
                    return;
                }
                let files = storage::list(&dir).unwrap();
                assert_eq!(files.len(), 1);
                assert_eq!(storage::read(&files[0]).unwrap().total(), 2);
                println!(
                    "Checkpoint saved after {:.2}s",
                    v.start.elapsed().as_secs_f64()
                );
                assert!(v.state.borrow_mut().input(MOUSE, true, v.start.elapsed()));
                phase.set(true);
                v.finish(false);
                return;
            }
            let files = storage::list(&dir).unwrap();
            assert_eq!(files.len(), 1);
            let r = storage::read(&files[0]).unwrap();
            assert_eq!(r.count(13), 1);
            assert_eq!(r.count(MOUSE), 2);
            fs::remove_file(dir.join("history.redb")).unwrap();
            fs::remove_dir(&dir).unwrap();
            fs::remove_dir(&root).unwrap();
            println!("End session: 1 session, 1 key, 2 clicks");
            std::process::exit(0);
        })
    });
    // 메인 런 루프에서 임시 DB 저장 결과만 확인. 실제 입력 탭과 사용자 설정은 사용하지 않음
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.25, true, &check);
    }
    app.run();
    Err("History check interrupted")
}

#[cfg(feature = "latency-check")]
thread_local! {
    static PRESSES: RefCell<Vec<(u16, Instant)>> = const { RefCell::new(Vec::new()) };
    static HIGHLIGHTS: RefCell<Vec<Duration>> = const { RefCell::new(Vec::new()) };
    static MARKS: Cell<[Option<Instant>; 3]> = const { Cell::new([None; 3]) };
}

#[cfg(feature = "latency-check")]
pub(super) fn highlight(code: u16) {
    PRESSES.with_borrow_mut(|pending| {
        pending.retain(|&(key, start)| {
            if key == code {
                HIGHLIGHTS.with_borrow_mut(|samples| samples.push(start.elapsed()));
            }
            key != code
        });
    });
}

#[cfg(feature = "latency-check")]
pub(super) fn mark(index: usize) {
    if !matches!(
        fade_probe::MODE.get(),
        fade_probe::Mode::Off | fade_probe::Mode::Sync
    ) {
        let mut times = MARKS.get();
        times[index] = Some(Instant::now());
        MARKS.set(times);
    }
}

#[cfg(feature = "latency-check")]
fn report_stages(samples: &[[Duration; 4]]) {
    let limit = Duration::from_micros(100);
    let mut slow = 0;
    let mut slow_ui = 0;
    for row in samples {
        if row.iter().sum::<Duration>() > limit {
            slow += 1;
            if row[2] > limit {
                slow_ui += 1;
            }
        }
    }
    print!("STAGES {slow} {slow_ui}");
    for i in 0..4 {
        let mut values: Vec<_> = samples.iter().map(|row| row[i]).collect();
        print!(" {}", p99(&mut values).as_nanos());
    }
    println!();
}
