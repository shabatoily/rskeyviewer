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
    let _app = NSApplication::sharedApplication(mtm);
    let mut presets = Presets::default();
    let mut layout = Layout::default();
    let mut events = Vec::new();
    for down in [true, false] {
        for code in [2, 3, 38, 40] {
            if down {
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
    presets.update(layout);
    Viewer::install(mtm, None, PathBuf::new(), presets)?;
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
            println!("fade={fade}ms, 4-key AppKit draw p99 {:?}", p99(&mut draws));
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
