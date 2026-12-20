use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const HISTORY_SECONDS: u64 = 60;
pub const KEYBOARD_TOTAL: u16 = u16::MAX - 1;

// 초별 누적값으로 저장해 긴 구간도 두 번의 이진 탐색으로 집계
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Series(pub(crate) Vec<(u64, u64)>);
impl Series {
    fn push(&mut self, sec: u64) {
        let next = self.total() + 1;
        match self.0.last_mut() {
            Some((s, n)) if *s == sec => *n = next,
            _ => self.0.push((sec, next)),
        }
    }
    fn total(&self) -> u64 {
        self.0.last().map_or(0, |p| p.1)
    }
    fn before(&self, end: u64) -> u64 {
        let i = self.0.partition_point(|p| p.0 < end);
        self.0[..i].last().map_or(0, |p| p.1)
    }
    fn range(&self, start: u64, end: u64) -> u64 {
        self.before(end) - self.before(start)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub started_ms: u64,
    pub preset: String,
    pub elapsed: Duration,
    #[serde(skip)]
    pub saved: Option<u64>,
    #[serde(flatten)]
    keyboard: Counts,
    #[serde(default)]
    mouse: Counts,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    #[serde(deserialize_with = "read_keys")]
    keys: BTreeMap<u16, Series>,
    all: Series,
    peak: Option<(u64, u64)>,
}
impl Default for Record {
    fn default() -> Self {
        Self {
            started_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            preset: "Default".into(),
            elapsed: Duration::ZERO,
            saved: None,
            keyboard: Counts::default(),
            mouse: Counts::default(),
        }
    }
}
impl Record {
    pub(crate) fn series_mut(&mut self) -> impl Iterator<Item = (u16, &mut Series)> {
        // 집계용 슬롯은 키 코드 및 마우스 버튼 범위와 독립적으로 유지
        let all = KEYBOARD_TOTAL;
        self.keyboard
            .keys
            .iter_mut()
            .chain(self.mouse.keys.iter_mut())
            .map(|(&code, s)| (code, s))
            .chain([
                (all, &mut self.keyboard.all),
                (all + 1, &mut self.mouse.all),
            ])
    }

    pub fn checkpointed(&mut self, second: u64) {
        self.saved = Some(second);
        let from = self.retained_from();
        for (_, series) in self.series_mut() {
            // 화면에 남길 최근 구간과 마지막 초의 증가량·최고값 계산에 필요한 직전 누적값 보존
            let n = series.0.partition_point(|p| p.0 < from).saturating_sub(2);
            if n > 0 {
                series.0.drain(..n);
                if series.0.capacity() > 256 {
                    series.0.shrink_to(128);
                }
            }
        }
    }
    pub fn retained_from(&self) -> u64 {
        self.saved.unwrap_or(0).saturating_sub(HISTORY_SECONDS)
    }
    pub fn counts(&self, mouse: bool) -> &Counts {
        if mouse { &self.mouse } else { &self.keyboard }
    }
    fn for_code(&mut self, code: u16) -> &mut Counts {
        if code >= crate::layout::MOUSE {
            &mut self.mouse
        } else {
            &mut self.keyboard
        }
    }
    pub fn total(&self) -> u64 {
        self.keyboard.total().saturating_add(self.mouse.total())
    }
    pub fn count(&self, code: u16) -> u64 {
        self.counts(code >= crate::layout::MOUSE)
            .keys
            .get(&code)
            .map_or(0, Series::total)
    }
    pub fn register(&mut self, code: u16) {
        self.for_code(code).keys.entry(code).or_default();
    }
    pub fn metadata_valid(&self) -> bool {
        [&self.keyboard, &self.mouse].into_iter().all(|counts| {
            counts.all.0.is_empty()
                && counts.keys.values().all(|s| s.0.is_empty())
                && counts
                    .peak
                    .is_none_or(|(sec, _)| sec < self.elapsed.as_secs())
        }) && self.keyboard.keys.keys().all(|&c| c < crate::layout::MOUSE)
            && self
                .mouse
                .keys
                .keys()
                .all(|&c| (crate::layout::MOUSE..crate::layout::INPUTS as u16).contains(&c))
    }
    pub fn valid_tail(&self) -> bool {
        [&self.keyboard, &self.mouse].into_iter().all(|counts| {
            counts
                .keys
                .values()
                .try_fold(0u64, |acc, s| acc.checked_add(s.total()))
                == Some(counts.total())
                && (self.retained_from()..=self.elapsed.as_secs()).all(|sec| {
                    counts
                        .keys
                        .values()
                        .map(|s| s.range(sec, sec + 1))
                        .sum::<u64>()
                        == counts.at(sec)
                })
        })
    }
    pub fn valid(&self) -> bool {
        self.keyboard.valid(self.elapsed, 0..crate::layout::MOUSE)
            && self.mouse.valid(
                self.elapsed,
                crate::layout::MOUSE..crate::layout::INPUTS as u16,
            )
    }
}
impl Counts {
    pub fn total(&self) -> u64 {
        self.all.total()
    }
    pub fn at(&self, sec: u64) -> u64 {
        self.all.range(sec, sec + 1)
    }
    pub fn frequency(&self, start: u64, end: u64) -> Vec<(u16, u64)> {
        self.frequency_with(start, end, 0, None)
    }
    pub fn frequency_with(
        &self,
        start: u64,
        end: u64,
        from: u64,
        older: Option<&Self>,
    ) -> Vec<(u16, u64)> {
        let mut rows: Vec<_> = self
            .keys
            .iter()
            .map(|(&k, s)| {
                let before = |bound| {
                    if bound < from {
                        older
                            .and_then(|c| c.keys.get(&k))
                            .map_or(0, |old| old.before(bound))
                    } else {
                        s.before(bound)
                    }
                };
                (k, before(end).saturating_sub(before(start)))
            })
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.1));
        rows
    }
    pub fn peak(&self, elapsed: Duration) -> Option<(u64, u64)> {
        if elapsed.as_secs() == 0 {
            return None;
        }
        let mut best = self.peak.unwrap_or((0, 0));
        if let Some(&(s, _)) = self.all.0.last()
            && s < elapsed.as_secs()
        {
            let n = self.at(s);
            if n > best.1 {
                best = (s, n)
            }
        }
        Some(best)
    }
    fn press(&mut self, code: u16, elapsed: Duration) {
        let sec = elapsed.as_secs();
        if self.all.0.last().is_some_and(|p| p.0 != sec) {
            self.peak = self.peak(elapsed)
        }
        self.keys.entry(code).or_default().push(sec);
        self.all.push(sec)
    }
    fn valid(&self, elapsed: Duration, codes: std::ops::Range<u16>) -> bool {
        let ordered = |s: &Series| {
            s.0.first().is_none_or(|p| p.1 > 0)
                && s.0.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1)
                && s.0.last().is_none_or(|p| p.0 <= elapsed.as_secs())
        };
        if elapsed.as_secs() >= u64::MAX / 2 || !ordered(&self.all) {
            return false;
        }
        // 빈 초가 긴 세션도 실제 입력이 있던 초만 검증
        let mut remaining = Vec::with_capacity(self.all.0.len());
        let mut previous = 0;
        let mut peak = None;
        for (i, &(second, total)) in self.all.0.iter().enumerate() {
            let count = total - previous;
            remaining.push(count);
            previous = total;
            // 마지막 입력 구간은 조회 시 완료 여부를 판단하므로 캐시에서 제외
            if i + 1 < self.all.0.len() && peak.is_none_or(|(_, n)| count > n) {
                peak = Some((second, count));
            }
        }
        if self.peak != peak {
            return false;
        }
        for (&code, series) in &self.keys {
            if !codes.contains(&code) || !ordered(series) {
                return false;
            }
            let mut previous = 0;
            for &(second, total) in &series.0 {
                let Ok(i) = self.all.0.binary_search_by_key(&second, |p| p.0) else {
                    return false;
                };
                let Some(left) = remaining[i].checked_sub(total - previous) else {
                    return false;
                };
                remaining[i] = left;
                previous = total;
            }
        }
        remaining.into_iter().all(|n| n == 0)
    }
}
#[derive(Default)]
pub struct Session {
    pub record: Record,
    since: Option<Duration>,
    pub stopped: bool,
}
impl Session {
    pub fn elapsed(&self, now: Duration) -> Duration {
        self.record.elapsed + self.since.map_or(Duration::ZERO, |s| now.saturating_sub(s))
    }
    pub fn pause(&mut self, now: Duration) {
        self.record.elapsed = self.elapsed(now);
        self.since = None
    }
    pub fn resume(&mut self, now: Duration) {
        if !self.stopped && self.since.is_none() {
            if self.record.elapsed.is_zero() && self.record.total() == 0 {
                self.record.started_ms = Record::default().started_ms
            }
            self.since = Some(now);
        }
    }
    pub fn press(&mut self, code: u16, now: Duration) -> bool {
        if self.since.is_none() {
            return false;
        }
        let elapsed = self.elapsed(now);
        self.record.for_code(code).press(code, elapsed);
        true
    }
}
// flatten을 거친 JSON 객체의 키는 숫자 변환 없이 문자열로 전달됨
fn read_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<u16, Series>, D::Error> {
    BTreeMap::<String, Series>::deserialize(d)?
        .into_iter()
        .map(|(code, series)| {
            code.parse()
                .map(|id| (id, series))
                .map_err(serde::de::Error::custom)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    #[test]
    fn mouse_archive_and_legacy_keyboard() {
        use crate::layout::MOUSE;
        let mut session = Session::default();
        session.resume(ms(0));
        session.press(MOUSE, ms(200));
        session.press(MOUSE + 1, ms(500));
        session.press(MOUSE, ms(1100));
        session.pause(ms(2100));
        let mut data = serde_json::to_value(&session.record).unwrap();
        let r: Record = serde_json::from_slice(&serde_json::to_vec(&data).unwrap()).unwrap();
        assert!(r.valid());
        assert_eq!(r.total(), 3);
        assert_eq!(r.keyboard.total(), 0);
        assert_eq!(r.mouse.peak(r.elapsed), Some((0, 2)));
        assert_eq!(r.mouse.frequency(0, 3), [(MOUSE, 2), (MOUSE + 1, 1)]);
        data["mouse"]["keys"] = serde_json::json!({"1":[[0,2],[1,3]]});
        assert!(
            !serde_json::from_value::<Record>(data.clone())
                .unwrap()
                .valid()
        );
        data.as_object_mut().unwrap().remove("mouse");
        data["keys"] = serde_json::json!({"13":[[0,1]]});
        data["all"] = serde_json::json!([[0, 1]]);
        let legacy: Record = serde_json::from_value(data).unwrap();
        assert!(legacy.valid());
        assert_eq!(legacy.count(13), 1);
        assert_eq!(legacy.mouse.total(), 0);
    }
    #[test]
    fn example_and_boundaries() {
        let mut s = Session::default();
        s.resume(ms(0));
        for (t, k) in [(200, 2), (200, 3), (900, 3), (1100, 2)] {
            s.press(k, ms(t));
        }
        assert_eq!(s.record.keyboard.peak(ms(999)), None);
        assert_eq!(s.record.keyboard.peak(ms(2200)), Some((0, 3)));
        assert_eq!(s.record.keyboard.frequency(0, 1), [(3, 2), (2, 1)]);
        assert_eq!(s.record.keyboard.frequency(0, 3), [(2, 2), (3, 2)]);
        assert_eq!(s.record.keyboard.at(2), 0);
    }
    #[test]
    fn pause_gaps_and_first_tie() {
        let mut s = Session::default();
        s.resume(ms(500));
        s.pause(ms(1500));
        assert!(!s.press(2, ms(2000)));
        s.resume(ms(4000));
        s.press(2, ms(4000));
        assert_eq!(s.record.keyboard.peak(ms(1000)), Some((0, 0)));
        s.press(3, ms(8000));
        assert_eq!(s.record.keyboard.at(1), 1);
        assert_eq!(s.record.keyboard.peak(ms(6000)), Some((1, 1)));
        s.pause(ms(9000));
        s.stopped = true;
        s.resume(ms(10000));
        assert!(!s.press(2, ms(11000)));
        assert_eq!(s.elapsed(ms(12000)), ms(6000));
    }
}
