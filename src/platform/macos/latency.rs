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
    let quick = match args.next().as_deref() {
        None => false,
        Some("--quick") => true,
        _ => return Err("Expected --quick"),
    };
    if args.next().is_some() {
        return Err("Unexpected benchmark argument");
    }
    let mut presets = Presets::default();
    let rate = match mode.as_str() {
        "" | "macbook" => None,
        "heavy" => Some(100),
        "normal" | "four" => Some(10),
        _ => return Err("Unknown benchmark scenario"),
    };
    if !mode.is_empty() {
        builtins::install(&mut presets);
        presets.active = if mode == "four" { "4 Keys" } else { "MacBook" }.into();
        assert_eq!(
            presets.current().tiles.len(),
            if mode == "four" { 4 } else { 77 }
        );
    }
    let mut layout = Layout::default();
    let mut events = Vec::new();
    for down in [true, false] {
        for code in [2, 3, 38, 40] {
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
    if let Some(rate) = rate {
        return measure_load(&app, rate, quick, move |index| {
            let (kind, event) = &events[index];
            // 합성 이벤트는 앱 내부 콜백에만 전달하며 시스템 입력 큐에는 게시하지 않음
            unsafe {
                on_event(
                    std::ptr::null_mut(),
                    *kind,
                    NonNull::from(&**event),
                    std::ptr::null_mut(),
                );
            }
        });
    }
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
                        let before = FRAMES.get();
                        let start = Instant::now();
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
            check("Callback through invalidation", &mut callbacks);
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
    send: impl Fn(usize) + 'static,
) -> Result<(), &'static str> {
    let idle_secs = if quick {
        2.
    } else if rate == 100 {
        60.
    } else {
        3.
    };
    let phase_len = rate
        * if quick {
            2
        } else if rate == 100 {
            30
        } else {
            15
        };
    with_view(|v| {
        v.configure();
        v.window.setIgnoresMouseEvents(true);
        v.window.setLevel(NSNormalWindowLevel);
        v.window.orderFront(None);
        v.window.display();
        v.state.borrow_mut().resume(v.start.elapsed());
    });
    let step = Cell::new(0usize);
    let load = RcBlock::new(move |timer: NonNull<NSTimer>| {
        with_view(|v| {
            let i = step.get();
            if i == 0 || i == phase_len {
                v.state.borrow_mut().layout.style.fade_ms = Some(if i == 0 { 0 } else { 150 });
                println!("LOAD {i} frames={}", FRAMES.get());
            }
            // 같은 키의 두 번째 누름은 집계에서 제외되고, 뒤쪽 네 이벤트는 뗌에 해당
            let key = i % 4;
            send(key);
            send(key);
            send(key + 4);
            step.set(i + 1);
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
                assert!(!v.kps_view.isHidden() && v.displayed_kps.get() > 0);
            }
            if i + 1 == phase_len * 2 {
                // 현재 실행 중인 반복 타이머를 중지한 뒤 마지막 KPS 만료까지 대기
                unsafe {
                    timer.as_ref().invalidate();
                }
                let end = RcBlock::new(move |_: NonNull<NSTimer>| {
                    with_view(|v| {
                        let s = v.state.borrow();
                        let counts = [2, 3, 38, 40].map(|code| s.session.record.count(code));
                        assert_eq!(counts, [(phase_len / 2) as u64; 4]);
                        assert_eq!(s.kps.count(), 0);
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
                        if quick { 1.5 } else { 3. },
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
            if quick { 0.5 } else { 2. },
            false,
            &idle,
        );
    }
    app.run();
    Err("Benchmark interrupted")
}
