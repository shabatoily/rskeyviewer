use super::ui::{KpsView, rect};
use super::*;
use objc2::{AnyThread, runtime::AnyObject};

pub(super) fn text(value: &str, area: NSRect, size: f64, color: &NSColor) {
    TextLayout::new(value, area, size, "System", color).draw(area)
}

type Attributes = Retained<NSDictionary<NSString, AnyObject>>;

struct TextLayout {
    string: Retained<NSAttributedString>,
    dim: NSSize,
    font: Retained<NSFont>,
    attrs: Attributes,
}

impl TextLayout {
    fn attributes(font: &NSFont, color: &NSColor) -> Attributes {
        // 두 AppKit 속성 키는 프로세스 수명 동안 유효
        unsafe {
            NSDictionary::<NSString, AnyObject>::from_slices(
                &[NSFontAttributeName, NSForegroundColorAttributeName],
                &[font, color],
            )
        }
    }

    fn styled(string: &NSString, attrs: &Attributes) -> Retained<NSAttributedString> {
        // 속성 딕셔너리는 글꼴과 글자색만 포함
        unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                string,
                Some(attrs),
            )
        }
    }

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
            let attrs = Self::attributes(&font, color);
            let styled = Self::styled(&string, &attrs);
            let dim = styled.size();
            if dim.width <= area.size.width || size <= 6. {
                return Self {
                    string: styled,
                    dim,
                    font,
                    attrs,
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

struct TextSlot {
    count: Option<u64>,
    color: Retained<NSColor>,
    layout: TextLayout,
    fitted: bool,
}

impl TextSlot {
    fn draw(
        slot: &mut Option<Self>,
        code: u16,
        count: Option<u64>,
        area: NSRect,
        style: &Style,
        color: &Retained<NSColor>,
    ) {
        let index = usize::from(count.is_some());
        let size = f64::from(style.size[index].unwrap_or([20, 12][index]));
        if let Some(c) = slot {
            if c.color != *color {
                c.layout.attrs = TextLayout::attributes(&c.layout.font, color);
                c.color = color.clone();
                if c.count == count {
                    // 페이드로 색상만 바뀌면 문자열 크기는 그대로 유지
                    c.layout.string =
                        TextLayout::styled(&c.layout.string.string(), &c.layout.attrs);
                }
            }
            if c.count == count {
                return c.layout.draw(area);
            }
            if !c.fitted
                && let Some(n) = count
            {
                let string =
                    TextLayout::styled(&NSString::from_str(&n.to_string()), &c.layout.attrs);
                let dim = string.size();
                if dim.width <= area.size.width {
                    c.count = count;
                    c.layout.string = string;
                    c.layout.dim = dim;
                    return c.layout.draw(area);
                }
            }
        }
        let name = style.font_name(index);
        let layout = match count {
            Some(n) => TextLayout::new(&n.to_string(), area, size, name, color),
            None => TextLayout::new(labels::name(code), area, size, name, color),
        };
        layout.draw(area);
        // 너비에 맞춰 축소된 글꼴은 다음 숫자에 그대로 적용하지 않음
        let fitted = layout.font.pointSize() < size.min(area.size.height * 0.8);
        *slot = Some(Self {
            count,
            color: color.clone(),
            layout,
            fitted,
        });
    }
}

struct Face {
    inset: i32,
    path: Retained<NSBezierPath>,
    label: NSRect,
    count: Option<NSRect>,
    label_text: Option<TextSlot>,
    count_text: Option<TextSlot>,
}

impl Face {
    fn new(area: NSRect, inset: i32, counts: bool, outer: &Retained<NSBezierPath>) -> Self {
        let x = area.origin.x as i32 + inset;
        let y = area.origin.y as i32 + inset;
        let width = area.size.width as i32 - 2 * inset;
        let h = area.size.height as i32 - 2 * inset;
        let path = if inset == 0 {
            outer.clone()
        } else {
            rounded(rect(x, y, width, h), (7 - inset) as f64)
        };
        let (left, w) = (x + 1, width - 2);
        // 낮은 방향키는 위아래로 나누면 글자가 너무 작아지므로 좌우로 배치
        let (label, count) = if !counts {
            (rect(left, y, w, h), None)
        } else if area.size.height < 40. {
            (
                rect(left, y, w / 2, h),
                Some(rect(left + w / 2, y, w - w / 2, h)),
            )
        } else {
            let extra = (area.size.height as i32 / 3).clamp(16, 56);
            (
                rect(left, y, w, h - extra),
                Some(rect(left, y + h - extra, w, extra)),
            )
        };
        Self {
            inset,
            path,
            label,
            count,
            label_text: None,
            count_text: None,
        }
    }
}

#[derive(Default)]
struct Paint([OnceCell<Retained<NSColor>>; 2]);
impl Paint {
    fn color(&self, pair: [Option<u32>; 2], amount: f64) -> Retained<NSColor> {
        if amount == 0. || amount == 1. || pair[0] == pair[1] {
            let index = usize::from(amount == 1. && pair[0] != pair[1]);
            return self.0[index]
                .get_or_init(|| appearance::blend(pair, amount))
                .clone();
        }
        appearance::blend(pair, amount)
    }
}

pub(super) struct TileCache {
    area: NSRect,
    code: u16,
    base: Style,
    custom: Style,
    counts: bool,
    style: Style,
    outer: Retained<NSBezierPath>,
    background: Paint,
    foreground: Paint,
    border: Paint,
    faces: Vec<Face>,
}
impl TileCache {
    pub(super) fn get<'a>(
        slot: &'a mut Option<Self>,
        tile: &Tile,
        area: NSRect,
        layout: &Layout,
    ) -> &'a mut Self {
        if slot.as_ref().is_some_and(|c| {
            c.area != area
                || c.code != tile.code
                || c.base != layout.style
                || c.custom != tile.style
                || c.counts != layout.counts
        }) {
            *slot = None;
        }
        slot.get_or_insert_with(|| Self {
            area,
            code: tile.code,
            base: layout.style,
            custom: tile.style,
            counts: layout.counts,
            style: tile.style.resolve(&layout.style),
            outer: rounded(area, 7.),
            background: Paint::default(),
            foreground: Paint::default(),
            border: Paint::default(),
            faces: Vec::new(),
        })
    }
    pub(super) fn draw(&mut self, amount: f64, record: &crate::stats::Record) {
        let style = &self.style;
        let [a, b] = style.width.map(|w| f64::from(w.unwrap_or_default()));
        let inset = (a * (1. - amount) + b * amount).round() as i32;
        // 테두리 두께는 0~6. 실제 표시된 두께의 경로와 텍스트 영역만 생성
        let i = self
            .faces
            .iter()
            .position(|f| f.inset == inset)
            .unwrap_or_else(|| {
                self.faces
                    .push(Face::new(self.area, inset, self.counts, &self.outer));
                self.faces.len() - 1
            });
        let face = &mut self.faces[i];
        if inset > 0 {
            self.border.color(style.border, amount).setFill();
            self.outer.fill();
        }
        let fg = self.foreground.color(style.foreground, amount);
        self.background.color(style.background, amount).setFill();
        face.path.fill();
        TextSlot::draw(
            &mut face.label_text,
            self.code,
            None,
            face.label,
            style,
            &fg,
        );
        if let Some(area) = face.count {
            TextSlot::draw(
                &mut face.count_text,
                self.code,
                Some(record.count(self.code)),
                area,
                style,
                &fg,
            );
        }
    }
}

fn rounded(area: NSRect, r: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, r, r)
}

pub(super) fn fill(area: NSRect, color: &NSColor, r: f64) {
    color.setFill();
    rounded(area, r).fill();
}
#[derive(Default)]
pub(super) struct Rate {
    value: Cell<usize>,
    next: Cell<Duration>,
    layouts: RefCell<[Option<(usize, TextLayout)>; 4]>,
}

impl Rate {
    pub(super) fn reset_deadline(&self) {
        self.next.set(Duration::ZERO);
    }
    pub(super) fn get(&self) -> usize {
        self.value.get()
    }

    fn update(&self, value: usize, now: Duration) -> (bool, Option<Duration>) {
        let old = self.get();
        if old == value {
            return (false, None);
        }
        // 첫 입력과 0 복귀는 즉시 표시. 연속 변경은 숫자만 약 30Hz로 병합
        if old != 0 && value != 0 && now < self.next.get() {
            return (false, Some(self.next.get()));
        }
        self.value.set(value);
        self.next.set(now + Duration::from_millis(33));
        (true, None)
    }

    pub(super) fn refresh(
        &self,
        window: &mut Kps,
        now: Duration,
        view: &KpsView,
        x: i32,
    ) -> Option<Duration> {
        let expiry = window.expire(now).map(|delay| now + delay);
        let (changed, pending) = self.update(window.count(), now);
        if changed {
            view.setNeedsDisplayInRect(rect(x, 0, 88, 24));
        }
        expiry.into_iter().chain(pending).min()
    }
    pub(super) fn draw(&self, view: &KpsView, x: i32, unit: &str) {
        let area = rect(x, 0, 88, 24);
        if !view.needsToDrawRect(area) {
            return;
        }
        let value = self.get();
        let mut layouts = self.layouts.borrow_mut();
        // 표시값 주변의 반복을 활용하되 세션 길이나 최대 입력률에 따라 캐시가 커지지 않게 제한
        let index = value % layouts.len();
        let slot = &mut layouts[index];
        if let Some((n, layout)) = slot
            && *n == value
        {
            return layout.draw(area);
        }
        let layout = TextLayout::new(
            &crate::messages::common::rate(value, unit),
            area,
            13.,
            "System",
            &NSColor::whiteColor(),
        );
        layout.draw(area);
        *slot = Some((value, layout));
    }
}

#[test]
fn rate_coalesces_changes_but_keeps_first_and_last() {
    let rate = Rate::default();
    let ms = Duration::from_millis;
    assert_eq!(rate.update(1, ms(0)), (true, None));
    assert_eq!(rate.update(2, ms(10)), (false, Some(ms(33))));
    assert_eq!(rate.update(4, ms(20)), (false, Some(ms(33))));
    assert_eq!(rate.get(), 1);
    assert_eq!(rate.update(4, ms(33)), (true, None));
    assert_eq!(rate.update(3, ms(34)), (false, Some(ms(66))));
    assert_eq!(rate.update(4, ms(35)), (false, None));
    assert_eq!(rate.update(0, ms(36)), (true, None));
    assert_eq!(rate.update(1, ms(37)), (true, None));
}

#[test]
fn tile_cache_tracks_editing_and_custom_styles() {
    objc2::rc::autoreleasepool(|_| {
        let mut layout = Layout::default();
        layout.add_sized(123, (48, 24)).unwrap();
        let area = rect(12, 12, 48, 24);
        let mut slot = None;
        let current = TileCache::get(&mut slot, &layout.tiles[0], area, &layout);
        let outer = current.outer.clone();
        let face = Face::new(area, 2, true, &outer);
        assert_eq!(face.label, rect(15, 14, 21, 20));
        assert_eq!(face.count, Some(rect(36, 14, 21, 20)));
        assert!(std::ptr::eq(
            &*outer,
            &*TileCache::get(&mut slot, &layout.tiles[0], area, &layout).outer
        ));
        layout.tiles[0].style.width[1] = Some(5);
        layout.style.size[0] = Some(18);
        let current = TileCache::get(&mut slot, &layout.tiles[0], area, &layout);
        assert_eq!(current.style.width[1], Some(5));
        assert_eq!(current.style.size[0], Some(18));
        layout.counts = false;
        layout.tiles[0].code = 13;
        let moved = rect(20, 32, 48, 56);
        let current = TileCache::get(&mut slot, &layout.tiles[0], moved, &layout);
        assert_eq!(current.code, 13);
        assert_eq!(current.area, moved);
        assert!(!current.counts);
        let face = Face::new(moved, 0, current.counts, &current.outer);
        assert_eq!(face.label, rect(21, 32, 46, 56));
        assert!(face.count.is_none());
    });
}
