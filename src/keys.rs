use std::time::Duration;

#[derive(Default)]
pub struct Key {
    held: bool,
    pending_draw: bool,
    visible_until: Duration,
}

impl Key {
    pub fn sync(&mut self, held: bool) {
        self.held = held;
        self.pending_draw = false;
        self.visible_until = Duration::ZERO;
    }

    pub fn update(&mut self, down: bool, repeat: bool, now: Duration) -> bool {
        if repeat || self.held == down {
            return false;
        }
        self.held = down;
        if down {
            self.pending_draw = true;
            self.visible_until = now + Duration::from_millis(32);
        } else {
            self.visible_until = self.visible_until.max(now);
        }
        true
    }

    pub fn drawn(&mut self, now: Duration) {
        if self.pending_draw && !self.held {
            self.visible_until = self.visible_until.max(now);
        }
        self.pending_draw = false;
    }

    pub fn intensity(&self, now: Duration, fade: u16) -> (f64, Option<Duration>) {
        match self.remaining(now) {
            None => (1., None),
            Some(delay) if !delay.is_zero() => (1., Some(delay)),
            // 렌더링이 지연돼도 첫 강조 프레임은 생략하지 않음
            _ if self.pending_draw => (1., Some(Duration::from_millis(16))),
            _ if fade > 0 && !self.visible_until.is_zero() => {
                let duration = Duration::from_millis(fade.into());
                let left = duration.saturating_sub(now.saturating_sub(self.visible_until));
                if !left.is_zero() {
                    (
                        left.as_secs_f64() / duration.as_secs_f64(),
                        Some(left.min(Duration::from_millis(16))),
                    )
                } else {
                    (0., None)
                }
            }
            _ => (0., None),
        }
    }
    pub fn remaining(&self, now: Duration) -> Option<Duration> {
        (!self.held).then(|| self.visible_until.saturating_sub(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const START: Duration = Duration::ZERO;

    #[test]
    fn simultaneous_keys_and_repeats() {
        let [mut d, mut f] = [Key::default(), Key::default()];
        assert!(d.update(true, false, START));
        assert!(f.update(true, false, START));
        assert!(!d.update(true, true, START));
        assert!(!d.update(true, false, START));
        assert!(d.update(false, false, START));
        assert_eq!(f.remaining(START), None);
        assert_eq!(d.remaining(Duration::from_secs(1)), Some(START));
    }

    #[test]
    fn short_tap_and_repress_before_expiry() {
        let mut k = Key::default();
        k.update(true, false, START);
        k.update(false, false, Duration::from_millis(1));
        assert_eq!(
            k.remaining(Duration::from_millis(2)),
            Some(Duration::from_millis(30))
        );
        assert_eq!(k.remaining(Duration::from_millis(32)), Some(START));
        k.update(true, false, Duration::from_millis(20));
        assert_eq!(k.remaining(Duration::from_millis(32)), None);
    }

    #[test]
    fn resume_while_held() {
        let mut k = Key::default();
        k.sync(true);
        assert!(!k.update(true, false, START));
        assert!(k.update(false, false, START));
        assert!(!k.update(true, true, START));
        assert!(k.update(true, false, START));
    }
}

#[derive(Default)]
pub struct Kps(std::collections::VecDeque<Duration>);
impl Kps {
    pub fn push(&mut self, now: Duration) {
        self.expire(now);
        self.0.push_back(now)
    }
    pub fn expire(&mut self, now: Duration) -> Option<Duration> {
        while let Some(first) = self.0.front() {
            let end = *first + Duration::from_secs(1);
            if end > now {
                return Some(end - now);
            }
            self.0.pop_front();
        }
        None
    }
    pub fn count(&self) -> usize {
        self.0.len()
    }
}
#[test]
fn sliding_second() {
    let mut k = Kps::default();
    for ms in [200, 200, 900, 1100] {
        k.push(Duration::from_millis(ms))
    }
    assert_eq!(k.count(), 4);
    assert_eq!(
        k.expire(Duration::from_millis(1200)),
        Some(Duration::from_millis(700))
    );
    assert_eq!(k.count(), 2);
    assert_eq!(k.expire(Duration::from_millis(2100)), None);
}

#[test]
fn fade_stops_and_repress_overrides_it() {
    let mut k = Key::default();
    let ms = Duration::from_millis;
    k.update(true, false, ms(0));
    k.drawn(ms(16));
    k.update(false, false, ms(80));
    assert_eq!(k.intensity(ms(80), 0), (0., None));
    assert_eq!(k.intensity(ms(130), 100).0, 0.5);
    k.update(true, false, ms(131));
    assert_eq!(k.intensity(ms(150), 100), (1., None));
    k.drawn(ms(150));
    k.update(false, false, ms(200));
    assert_eq!(k.intensity(ms(300), 100), (0., None));
}

#[test]
fn late_draw_shows_short_tap_once() {
    let ms = Duration::from_millis;
    let mut k = Key::default();
    k.update(true, false, ms(0));
    k.update(false, false, ms(4));
    assert_eq!(k.intensity(ms(40), 0), (1., Some(ms(16))));
    assert_eq!(k.intensity(ms(60), 0).0, 1.);
    k.drawn(ms(60));
    assert_eq!(k.intensity(ms(76), 0), (0., None));
    assert_eq!(k.intensity(ms(110), 100).0, 0.5);
    k.update(true, false, ms(120));
    k.sync(false);
    assert_eq!(k.intensity(ms(121), 100), (0., None));
}
