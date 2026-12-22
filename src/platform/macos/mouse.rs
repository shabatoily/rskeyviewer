use super::*;

pub(super) fn button(kind: CGEventType, number: i64) -> Option<(u16, bool)> {
    let index = match kind {
        CGEventType::LeftMouseDown | CGEventType::LeftMouseUp => 0,
        CGEventType::RightMouseDown | CGEventType::RightMouseUp => 1,
        CGEventType::OtherMouseDown | CGEventType::OtherMouseUp if (2..=4).contains(&number) => {
            number as u16
        }
        _ => return None,
    };
    Some((
        MOUSE + index,
        matches!(
            kind,
            CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown
        ),
    ))
}

pub(super) unsafe extern "C-unwind" fn on_mouse(
    proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    data: *mut c_void,
) -> *mut CGEvent {
    if matches!(
        kind,
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
    ) {
        // 마우스 탭만 중단되면 키보드 세션과 KPS는 유지
        dispatch2::DispatchQueue::main().exec_async(|| {
            with_view(|v| {
                v.update_mouse();
                let mut s = v.state.borrow_mut();
                s.cps = Kps::default();
                let ready = v.mouse_tap.borrow().is_some();
                for (i, key) in s.keys[MOUSE as usize..].iter_mut().enumerate() {
                    key.sync(ready && held(MOUSE + i as u16));
                }
                drop(s);
                v.redraw();
            })
        });
        return event.as_ptr();
    }
    // 같은 콜백 수명 안에서 원본 이벤트를 전달
    unsafe { on_event(proxy, kind, event, data) }
}

fn subscribe() -> Option<CFRetained<CFMachPort>> {
    let mask = [
        CGEventType::LeftMouseDown,
        CGEventType::LeftMouseUp,
        CGEventType::RightMouseDown,
        CGEventType::RightMouseUp,
        CGEventType::OtherMouseDown,
        CGEventType::OtherMouseUp,
    ]
    .into_iter()
    .fold(0, |mask, t| mask | (1u64 << t.0));
    // 키보드 탭과 독립적으로 해제할 수 있도록 메인 런 루프에 별도 등록
    let tap = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            mask,
            Some(on_mouse),
            std::ptr::null_mut(),
        )
    }?;
    let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0)?;
    // 런 루프가 소스를 보유하며 포트 무효화 시 함께 해제
    CFRunLoop::main()?.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    Some(tap)
}
impl Viewer {
    pub(super) fn update_mouse(&self) {
        let s = self.state.borrow();
        let enabled =
            self.tap.is_some() && s.monitoring && s.editor.is_none() && s.layout.has_mouse();
        let monitoring = s.monitoring;
        drop(s);
        let mut slot = self.mouse_tap.borrow_mut();
        if let Some(tap) = slot.as_ref() {
            if enabled && tap.is_valid() && CGEvent::tap_is_enabled(tap) {
                return;
            }
            tap.invalidate();
            log::info!("Mouse monitoring stopped");
            *slot = None;
        }
        if enabled {
            *slot = subscribe();
            if slot.is_none() {
                log::error!("{}", tr().error.mouse_monitor);
                if let Some(b) = self.status.button(self.window.mtm()) {
                    b.setTitle(&NSString::from_str(tr().menu.mouse_paused));
                }
                return;
            }
            log::info!("Mouse monitoring started");
        }
        if monitoring && let Some(b) = self.status.button(self.window.mtm()) {
            b.setTitle(&NSString::from_str(tr().menu.active));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mouse_buttons_and_boundaries() {
        let ms = Duration::from_millis;
        let mut s = State::new(Presets::default());
        s.layout.add(13).unwrap();
        for n in 0..5 {
            let (down, up) = match n {
                0 => (CGEventType::LeftMouseDown, CGEventType::LeftMouseUp),
                1 => (CGEventType::RightMouseDown, CGEventType::RightMouseUp),
                _ => (CGEventType::OtherMouseDown, CGEventType::OtherMouseUp),
            };
            let code = MOUSE + n as u16;
            assert_eq!(button(down, n), Some((code, true)));
            assert_eq!(button(up, n), Some((code, false)));
            s.layout.add(code).unwrap();
        }
        assert_eq!(button(CGEventType::OtherMouseDown, 5), None);
        assert_eq!(button(CGEventType::MouseMoved, 0), None);
        s.sync_with(ms(0), |_| false);
        for (t, code) in [(200, 13), (200, MOUSE), (500, MOUSE + 1), (1100, MOUSE)] {
            assert!(s.input(code, true, ms(t)));
            assert!(!s.input(code, true, ms(t)));
            assert!(s.input(code, false, ms(t)));
        }
        s.kps.expire(ms(1200));
        s.cps.expire(ms(1200));
        assert_eq!((s.kps.count(), s.cps.count()), (0, 2));
        assert_eq!(s.session.record.count(MOUSE), 2);
        assert_eq!(s.cps.expire(ms(2100)), None);
        s.interrupt(ms(2200));
        s.recover(ms(2300), true, |code| code == MOUSE);
        assert!(!s.input(MOUSE, true, ms(2400)));
        assert!(s.input(MOUSE, false, ms(2500)));
        assert!(s.input(MOUSE, true, ms(2600)));
        assert_eq!(s.session.record.count(MOUSE), 3);
    }
}
