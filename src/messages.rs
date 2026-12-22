mod catalog;

use catalog::{Catalog, Common, History, Preset, Style};
use std::sync::OnceLock;

const EN: &str = include_str!("../locales/en.json");
const KO: &str = include_str!("../locales/ko.json");
static STRINGS: OnceLock<Catalog<'static>> = OnceLock::new();

fn select(languages: impl IntoIterator<Item = impl AsRef<str>>) -> &'static str {
    for language in languages {
        let code = language
            .as_ref()
            .trim()
            .split(['-', '_', '.'])
            .next()
            .unwrap_or_default();
        if code.eq_ignore_ascii_case("ko") {
            return KO;
        }
        if code.eq_ignore_ascii_case("en") {
            return EN;
        }
    }
    EN
}

fn parse(source: &'static str) -> Catalog<'static> {
    serde_json::from_str(source).expect("Invalid embedded translation catalog")
}

// UI 구성 전 한 번 선택하고 저장 작업 스레드에서도 같은 문구를 사용
pub fn init(preferred: impl IntoIterator<Item = String>) {
    STRINGS.get_or_init(|| {
        let override_lang = std::env::var("RSKEYVIEWER_LANG").ok();
        parse(select(override_lang.into_iter().chain(preferred)))
    });
}

pub fn tr() -> &'static Catalog<'static> {
    STRINGS.get_or_init(|| parse(EN))
}

impl Common<'_> {
    pub fn save_failed(&self, error: impl std::fmt::Display) -> String {
        self.save_failed.replace("{error}", &error.to_string())
    }

    pub fn window_title(&self, preset: &str) -> String {
        format!("{} · {preset}", self.app)
    }
}

impl Preset<'_> {
    pub fn confirm_delete(&self, name: &str) -> String {
        self.confirm_delete.replace("{name}", name)
    }
}

impl Style<'_> {
    pub fn key_title(&self, key: &str) -> String {
        self.key_title.replace("{key}", key)
    }
}

pub fn clock(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

impl History<'_> {
    pub fn confirm_delete(&self, count: usize) -> String {
        self.confirm_delete.replace("{count}", &count.to_string())
    }

    pub fn saved_sessions(&self, count: usize) -> String {
        self.saved_sessions.replace("{count}", &count.to_string())
    }

    fn count(&self, mouse: bool, n: u64) -> String {
        let template = if mouse { self.clicks } else { self.presses };
        template.replace("{n}", &n.to_string())
    }

    pub fn summary(&self, mouse: bool, total: u64, peak: Option<(u64, u64)>) -> String {
        let peak = peak.map_or_else(
            || "—".into(),
            |(sec, n)| {
                self.peak_at
                    .replace("{n}", &n.to_string())
                    .replace("{time}", &clock(sec))
            },
        );
        format!("{}     {} {peak}", self.count(mouse, total), self.peak)
    }

    pub fn detail(&self, mouse: bool, sec: u64, count: u64) -> String {
        format!("{}   ·   {}", clock(sec), self.count(mouse, count))
    }

    pub fn scale(&self, max: u64) -> String {
        self.scale.replace("{max}", &max.to_string())
    }

    pub fn selection(
        &self,
        mouse: bool,
        span: Option<(u64, u64)>,
        total: u64,
        items: usize,
    ) -> String {
        let range = match span {
            Some((start, stop)) => format!("{} – {}", clock(start), clock(stop)),
            None => self.all_seconds.into(),
        };
        let template = if mouse { self.buttons } else { self.keys };
        let items = template.replace("{n}", &items.to_string());
        format!("{range}   ·   {}   ·   {items}", self.count(mouse, total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_language_order_and_regional_variants() {
        assert_eq!(select(["en-US", "ko-KR"]), EN);
        assert_eq!(select(["ja", "KO_kr.UTF-8", "en"]), KO);
        assert_eq!(select(["ko-KR", "en"]), KO);
        assert_eq!(select(["koala", "fr"]), EN);
        assert_eq!(select(std::iter::empty::<&str>()), EN);
    }

    #[test]
    fn translations_preserve_placeholders() {
        use std::collections::BTreeMap;
        type Entries = BTreeMap<String, BTreeMap<String, String>>;
        let placeholders = |source| {
            let mut groups: Entries = serde_json::from_str(source).unwrap();
            for entries in groups.values_mut() {
                for text in entries.values_mut() {
                    assert!(!text.trim().is_empty());
                    let mut names: Vec<_> = text
                        .split('{')
                        .skip(1)
                        .map(|part| part.split_once('}').unwrap().0)
                        .collect();
                    names.sort_unstable();
                    *text = names.join(",");
                }
            }
            groups
        };
        assert_eq!(placeholders(EN), placeholders(KO));
    }

    #[test]
    fn korean_messages_keep_names_and_format_statistics() {
        let ko = parse(KO);
        assert_ne!(ko.menu.edit, parse(EN).menu.edit);
        assert!(
            ko.preset
                .confirm_delete("{name} · WASD")
                .contains("{name} · WASD")
        );
        assert!(ko.style.key_title("R ⇧").contains("R ⇧"));
        let peak = ko.history.summary(true, 120, Some((65, 4)));
        assert!(peak.contains("120") && peak.contains("4") && peak.contains("01:05"));
        let selection = ko.history.selection(false, Some((55, 70)), 99, 8);
        assert!(
            selection.contains("00:55 – 01:10")
                && selection.contains("99")
                && selection.contains('8')
        );
        assert!(!selection.contains('{') && !peak.contains('{'));
    }

    #[test]
    fn history_formats_input_units_and_time_ranges() {
        assert_eq!(tr().history.summary(false, 0, None), "0 presses     Peak —");
        assert_eq!(
            tr().history.summary(true, 12, Some((65, 4))),
            "12 clicks     Peak 4/s at 01:05"
        );
        assert_eq!(
            tr().history.selection(false, Some((59, 61)), 7, 3),
            "00:59 – 01:01   ·   7 presses   ·   3 keys"
        );
        assert_eq!(
            tr().history.selection(true, None, 8, 2),
            "All seconds   ·   8 clicks   ·   2 buttons"
        );
    }

    #[test]
    fn titles_preserve_user_names_and_physical_key_labels() {
        let name = "D/F · {KPS}";
        assert_eq!(tr().common.window_title(name), "rskeyviewer · D/F · {KPS}");
        assert_eq!(tr().style.key_title("R ⇧"), "Key style · R ⇧");
    }
}
