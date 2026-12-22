#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog<'a> {
    #[serde(borrow)]
    pub common: Common<'a>,
    #[serde(borrow)]
    pub menu: Menu<'a>,
    #[serde(borrow)]
    pub editor: Editor<'a>,
    #[serde(borrow)]
    pub preset: Preset<'a>,
    #[serde(borrow)]
    pub style: Style<'a>,
    #[serde(borrow)]
    pub history: History<'a>,
    #[serde(borrow)]
    pub error: Error<'a>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Common<'a> {
    pub app: &'a str,
    pub cancel: &'a str,
    pub save: &'a str,
    pub confirm: &'a str,
    pub mouse: &'a str,
    pub kps: &'a str,
    pub cps: &'a str,
    pub history: &'a str,
    pub save_failed: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Menu<'a> {
    pub active: &'a str,
    pub paused: &'a str,
    pub mouse_paused: &'a str,
    pub about: &'a str,
    pub edit: &'a str,
    pub switch: &'a str,
    pub retry: &'a str,
    pub quit: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Editor<'a> {
    pub keys: &'a str,
    pub counters: &'a str,
    pub overlay: &'a str,
    pub appearance: &'a str,
    pub presets: &'a str,
    pub add: &'a str,
    pub finish: &'a str,
    pub remove: &'a str,
    pub grid: &'a str,
    pub counts: &'a str,
    pub on_top: &'a str,
    pub clear_background: &'a str,
    pub click_through: &'a str,
    pub done: &'a str,
    pub undo_batch: &'a str,
    pub switch: &'a str,
    pub new: &'a str,
    pub duplicate: &'a str,
    pub rename: &'a str,
    pub delete: &'a str,
    pub all_keys: &'a str,
    pub selected: &'a str,
    pub use_common: &'a str,
    pub left: &'a str,
    pub right: &'a str,
    pub middle: &'a str,
    pub button_4: &'a str,
    pub button_5: &'a str,
    pub show_cps: &'a str,
    pub unsupported: &'a str,
    pub registered: &'a str,
    pub no_space: &'a str,
    pub paused: &'a str,
    pub batch_hint: &'a str,
    pub first_run_hint: &'a str,
    pub empty_hint: &'a str,
    pub drag_hint: &'a str,
    pub preview: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset<'a> {
    pub save_changes: &'a str,
    pub discard: &'a str,
    pub keep_editing: &'a str,
    pub switch_title: &'a str,
    pub switch: &'a str,
    pub new: &'a str,
    pub duplicate: &'a str,
    pub rename: &'a str,
    pub saving: &'a str,
    pub name_length: &'a str,
    pub name_taken: &'a str,
    pub confirm_delete: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style<'a> {
    pub fill: &'a str,
    pub text: &'a str,
    pub border: &'a str,
    pub width: &'a str,
    pub normal: &'a str,
    pub pressed: &'a str,
    pub key_font: &'a str,
    pub count_font: &'a str,
    pub fade: &'a str,
    pub fade_off: &'a str,
    pub apply: &'a str,
    pub select_key: &'a str,
    pub common: &'a str,
    pub key_title: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History<'a> {
    pub up: &'a str,
    pub down: &'a str,
    pub previous: &'a str,
    pub next: &'a str,
    pub current: &'a str,
    pub all_seconds: &'a str,
    pub peak: &'a str,
    pub end: &'a str,
    pub start: &'a str,
    pub reset: &'a str,
    pub delete_selected: &'a str,
    pub delete_all: &'a str,
    pub keyboard: &'a str,
    pub working: &'a str,
    pub select_current: &'a str,
    pub end_first: &'a str,
    pub confirm_reset: &'a str,
    pub save_failed: &'a str,
    pub saved: &'a str,
    pub stopped: &'a str,
    pub paused: &'a str,
    pub live: &'a str,
    pub empty: &'a str,
    pub read_failed: &'a str,
    pub loading: &'a str,
    pub hint: &'a str,
    pub date_format: &'a str,
    pub confirm_delete: &'a str,
    pub saved_sessions: &'a str,
    pub presses: &'a str,
    pub clicks: &'a str,
    pub keys: &'a str,
    pub buttons: &'a str,
    pub peak_at: &'a str,
    pub scale: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Error<'a> {
    pub monitoring_paused: &'a str,
    pub monitoring_help: &'a str,
    pub menu_bar: &'a str,
    pub already_initialized: &'a str,
    pub main_thread: &'a str,
    pub home: &'a str,
    pub read_settings: &'a str,
    pub allow_input: &'a str,
    pub keyboard_monitor: &'a str,
    pub input_source: &'a str,
    pub mouse_monitor: &'a str,
    pub invalid_layout: &'a str,
    pub active_preset: &'a str,
    pub invalid_style: &'a str,
    pub checkpoint: &'a str,
    pub session_metadata: &'a str,
    pub invalid_session: &'a str,
}
