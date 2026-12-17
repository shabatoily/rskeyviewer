use std::time::Duration;

#[derive(Default)]
pub struct Key {
    pub count: u64,
    held: bool,
    visible_until: Duration,
}

impl Key {
    pub fn sync(&mut self, held: bool) {
        self.held = held;
        self.visible_until = Duration::ZERO;
    }

    pub fn update(&mut self, down: bool, repeat: bool, now: Duration) -> bool {
        if repeat || self.held == down {
            return false;
        }
        self.held = down;
        if down {
            // 한 프레임 안에 끝나는 탭도 보이도록 표시만 연장
            self.count += 1;
            self.visible_until = now + Duration::from_millis(32);
        }
        true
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
