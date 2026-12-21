// 벤치마크 전용. MacBook 프리셋의 고정된 네 타일에서만 강조 레이어를 사용
use super::*;
use objc2::DefinedClass;
use objc2_quartz_core::{
    CABasicAnimation, CAMediaTiming, CAMediaTimingFunction, kCAMediaTimingFunctionLinear,
};
use render::TileCache;
use ui::rect;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Off,
    Standard,
    Batch,
    Sync,
    Reduced,
    Layers,
    Reuse,
}

thread_local! {
    pub(super) static MODE: Cell<Mode> = const { Cell::new(Mode::Off) };
    static VIEWS: RefCell<Vec<Retained<Highlight>>> = const { RefCell::new(Vec::new()) };
    static DRAWS: Cell<u64> = const { Cell::new(0) };
    static FADES: Cell<u64> = const { Cell::new(0) };
}

struct HighlightData {
    index: usize,
    count: Cell<Option<u64>>,
    cache: RefCell<Option<TileCache>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars=HighlightData]
    struct Highlight;
    impl Highlight {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            with_view(|v| {
                let s = v.state.borrow();
                let tile = &s.layout.tiles[self.ivars().index];
                let mut cache = self.ivars().cache.borrow_mut();
                TileCache::get(&mut cache, tile, self.bounds(), &s.layout)
                    .draw(1., &s.session.record);
                if MODE.get() == Mode::Reuse && self.alphaValue() > 0. {
                    assert_eq!(self.ivars().count.get(), Some(s.session.record.count(tile.code)));
                }
                DRAWS.set(DRAWS.get() + 1);
            })
        }
    }
);

pub(super) fn install(v: &Viewer, codes: [u16; 4]) {
    if !matches!(MODE.get(), Mode::Layers | Mode::Reuse) {
        return;
    }
    for code in codes {
        let (index, frame) = {
            let s = v.state.borrow();
            let index = s.tile_index[code as usize].unwrap();
            let t = &s.layout.tiles[index];
            (index, rect(12 + t.x, 12 + t.y, t.w, t.h))
        };
        let allocated = Highlight::alloc(v.window.mtm()).set_ivars(HighlightData {
            index,
            count: Cell::new(None),
            cache: RefCell::default(),
        });
        // 메인 스레드에서 NSView의 지정 초기화 메서드 사용
        let view: Retained<Highlight> =
            unsafe { objc2::msg_send![super(allocated),initWithFrame:frame] };
        view.setWantsLayer(true);
        view.setAlphaValue(0.);
        v.canvas.addSubview(&view);
        VIEWS.with_borrow_mut(|views| views.push(view));
    }
}

pub(super) fn update(index: usize, amount: f64, fade: u16, count: u64) {
    VIEWS.with_borrow(|views| {
        let Some(view) = views.iter().find(|v| v.ivars().index == index) else {
            return;
        };
        let layer = view.layer().expect("Missing backing layer");
        let key = ns_string!("opacity");
        if amount == 1. {
            // 캔버스의 갱신 영역에 함께 포함된 키는 표시 내용이 그대로면 재사용
            if MODE.get() == Mode::Reuse && view.ivars().count.replace(Some(count)) == Some(count) {
                return;
            }
            layer.removeAnimationForKey(key);
            view.setAlphaValue(1.);
            view.setNeedsDisplay(true);
        } else if view.alphaValue() > 0. {
            view.setAlphaValue(0.);
            if amount > 0. {
                let animation = CABasicAnimation::animationWithKeyPath(Some(key));
                // opacity는 NSNumber를 사용하며 선형 타이밍 상수는 프로세스 수명 동안 유효
                unsafe {
                    animation.setFromValue(Some(&NSNumber::new_f64(amount)));
                    animation.setToValue(Some(&NSNumber::new_f64(0.)));
                    animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(
                        kCAMediaTimingFunctionLinear,
                    )));
                }
                animation.setDuration(amount * f64::from(fade) / 1000.);
                layer.addAnimation_forKey(&animation, Some(key));
                FADES.set(FADES.get() + 1);
            }
        }
    });
}

pub(super) fn verify() {
    if !matches!(MODE.get(), Mode::Layers | Mode::Reuse) {
        return;
    }
    VIEWS.with_borrow(|views| {
        assert_eq!(views.len(), 4);
        for v in views {
            assert_eq!(v.alphaValue(), 0.);
            // 벤치마크에서 추가한 opacity 애니메이션의 종료 여부 확인
            assert!(unsafe { v.layer().unwrap().animationForKey(ns_string!("opacity")) }.is_none());
        }
    });
    assert!(DRAWS.get() > 0 && FADES.get() > 0);
    println!("LAYERS draws={} fades={}", DRAWS.get(), FADES.get());
}
