pub mod common {
    pub const APP: &str = "rskeyviewer";
    pub const CANCEL: &str = "Cancel";
    pub const SAVE: &str = "Save";
    pub const CONFIRM: &str = "Confirm";
    pub const MOUSE: &str = "Mouse";
    pub const KPS: &str = "KPS";
    pub const CPS: &str = "CPS";
    pub const HISTORY: &str = "Statistics & history";

    pub fn rate(value: usize, unit: &str) -> String {
        format!("{value} {unit}")
    }

    pub fn save_failed(error: impl std::fmt::Display) -> String {
        format!("Save failed: {error}")
    }
}

pub mod menu {
    pub const ACTIVE: &str = "RS Keys";
    pub const PAUSED: &str = "RS Paused";
    pub const MOUSE_PAUSED: &str = "RS Mouse Paused";
    pub const EDIT: &str = "Edit layout";
    pub const SWITCH: &str = "Switch preset…";
    pub const RETRY: &str = "Retry input monitoring";
    pub const QUIT: &str = "Quit";
}

pub mod editor {
    pub const KEYS: &str = "Keys & layout";
    pub const COUNTERS: &str = "Counters";
    pub const OVERLAY: &str = "Overlay";
    pub const APPEARANCE: &str = "Appearance";
    pub const PRESETS: &str = "Presets";
    pub const ADD: &str = "Add keys";
    pub const FINISH: &str = "Finish";
    pub const REMOVE: &str = "Remove";
    pub const GRID: &str = "Grid";
    pub const COUNTS: &str = "Counts";
    pub const ON_TOP: &str = "On top";
    pub const CLEAR_BACKGROUND: &str = "Clear BG";
    pub const CLICK_THROUGH: &str = "Click thru";
    pub const DONE: &str = "Done";
    pub const UNDO_BATCH: &str = "Undo batch";
    pub const SWITCH: &str = "Switch…";
    pub const NEW: &str = "New";
    pub const DUPLICATE: &str = "Duplicate";
    pub const RENAME: &str = "Rename";
    pub const DELETE: &str = "Delete";
    pub const ALL_KEYS: &str = "All keys…";
    pub const SELECTED: &str = "Selected…";
    pub const USE_COMMON: &str = "Use common";
    pub const LEFT: &str = "Left";
    pub const RIGHT: &str = "Right";
    pub const MIDDLE: &str = "Middle";
    pub const BUTTON_4: &str = "Button 4";
    pub const BUTTON_5: &str = "Button 5";
    pub const SHOW_CPS: &str = "Show CPS";
    pub const UNSUPPORTED: &str = "Unsupported key";
    pub const REGISTERED: &str = "Already registered";
    pub const NO_SPACE: &str = "No free space. Move or resize a key.";
    pub const PAUSED: &str = "Paused · RS Paused → Retry";
    pub const BATCH_HINT: &str = "Press keys to add them, then click Finish.";
    pub const FIRST_RUN_HINT: &str =
        "Done starts counting all displayed keys. Use Switch to choose a smaller layout.";
    pub const EMPTY_HINT: &str =
        "Click Add keys to start. Use RS Keys in the menu bar to return here.";
    pub const DRAG_HINT: &str = "Drag a key to move it or its lower-right corner to resize.";
    pub const PREVIEW: &str = "Hold to preview";

    pub fn window_title(preset: &str) -> String {
        format!("{} · {preset}", super::common::APP)
    }
}

pub mod preset {
    pub const SAVE_CHANGES: &str = "Save changes to this preset?";
    pub const DISCARD: &str = "Discard";
    pub const KEEP_EDITING: &str = "Keep editing";
    pub const SWITCH_TITLE: &str = "Switch preset";
    pub const SWITCH: &str = "Switch";
    pub const NEW: &str = "New preset";
    pub const DUPLICATE: &str = "Duplicate preset";
    pub const RENAME: &str = "Rename preset";
    pub const SAVING: &str = "Saving…";
    pub const NAME_LENGTH: &str = "Use 1–24 characters.";
    pub const NAME_TAKEN: &str = "That name is already in use.";

    pub fn confirm_delete(name: &str) -> String {
        format!("Delete “{name}”? Saved sessions will be kept.")
    }
}

pub mod style {
    pub const FILL: &str = "Fill";
    pub const TEXT: &str = "Text";
    pub const BORDER: &str = "Border";
    pub const WIDTH: &str = "Width";
    pub const NORMAL: &str = "Normal";
    pub const PRESSED: &str = "Pressed";
    pub const KEY_FONT: &str = "Key font";
    pub const COUNT_FONT: &str = "Count font";
    pub const FADE: &str = "Release fade (ms)";
    pub const FADE_OFF: &str = "0 = Off";
    pub const APPLY: &str = "Apply";
    pub const SELECT_KEY: &str = "Select a key first.";
    pub const COMMON: &str = "Common style";

    pub fn key_title(key: &str) -> String {
        format!("Key style · {key}")
    }
}

pub mod history {
    pub const UP: &str = "↑";
    pub const DOWN: &str = "↓";
    pub const PREVIOUS: &str = "‹ 60s";
    pub const NEXT: &str = "60s ›";
    pub const CURRENT: &str = "Current session";
    pub const ALL_SECONDS: &str = "All seconds";
    pub const PEAK: &str = "Peak";
    pub const END: &str = "End session";
    pub const START: &str = "Start new";
    pub const RESET: &str = "Reset";
    pub const DELETE_SELECTED: &str = "Delete selected";
    pub const DELETE_ALL: &str = "Delete all";
    pub const KEYBOARD: &str = "Keyboard";
    pub const WORKING: &str = "Working…";
    pub const SELECT_CURRENT: &str = "Select Current session first.";
    pub const END_FIRST: &str = "End the current session before starting a new one.";
    pub const CONFIRM_RESET: &str = "Discard current statistics and start over?";
    pub const SAVE_FAILED: &str = "Save failed. Session retained.";
    pub const SAVED: &str = "Saved";
    pub const STOPPED: &str = "Stopped";
    pub const PAUSED: &str = "Paused";
    pub const LIVE: &str = "Live";
    pub const EMPTY: &str = "No saved sessions";
    pub const READ_FAILED: &str = "Could not read history. Select All seconds to retry.";
    pub const LOADING: &str = "Loading…";
    pub const HINT: &str =
        "Drag bars to select  •  Shift + arrows to extend  •  Orange marks a partial second";
    pub const DATE_FORMAT: &str = "yyyy-MM-dd HH:mm:ss";

    pub fn clock(seconds: u64) -> String {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }

    pub fn confirm_delete(count: usize) -> String {
        format!("Permanently delete {count} saved session(s)?")
    }

    pub fn saved_sessions(count: usize) -> String {
        format!("Saved sessions ({count})")
    }

    pub fn session(preset: &str, status: &str, elapsed: u64) -> String {
        format!("{preset}  ·  {status}  ·  {}", clock(elapsed))
    }

    fn unit(mouse: bool) -> &'static str {
        if mouse { "clicks" } else { "presses" }
    }

    pub fn summary(mouse: bool, total: u64, peak: Option<(u64, u64)>) -> String {
        let peak = peak.map_or("—".into(), |(sec, n)| format!("{n}/s at {}", clock(sec)));
        format!("{total} {}     {PEAK} {peak}", unit(mouse))
    }

    pub fn detail(mouse: bool, sec: u64, count: u64) -> String {
        format!("{}   ·   {count} {}", clock(sec), unit(mouse))
    }

    pub fn scale(max: u64) -> String {
        format!("Scale  0 – {max}  / sec")
    }

    pub fn selection(mouse: bool, span: Option<(u64, u64)>, total: u64, items: usize) -> String {
        let range = match span {
            Some((start, stop)) => format!("{} – {}", clock(start), clock(stop)),
            None => ALL_SECONDS.into(),
        };
        let kind = if mouse { "buttons" } else { "keys" };
        format!("{range}   ·   {total} {}   ·   {items} {kind}", unit(mouse))
    }

    pub fn percentage(ratio: f64) -> String {
        format!("{:.1}%", ratio * 100.)
    }
}

pub mod error {
    pub const MONITORING_PAUSED: &str = "Input monitoring paused";
    pub const MONITORING_HELP: &str = "Enable Input Monitoring in System Settings > Privacy & Security, then retry. If monitoring stays paused, restart rskeyviewer.";
    pub const MENU_BAR: &str = "Menu bar unavailable";
    pub const ALREADY_INITIALIZED: &str = "Viewer already initialized";
    pub const MAIN_THREAD: &str = "Main thread required";
    pub const HOME: &str = "Missing home directory";
    pub const READ_SETTINGS: &str = "Unable to read settings.json. Original settings preserved.";
    pub const ALLOW_INPUT: &str =
        "Allow Input Monitoring in System Settings > Privacy & Security, then restart rskeyviewer.";
    pub const KEYBOARD_MONITOR: &str = "Unable to start keyboard monitoring";
    pub const INPUT_SOURCE: &str = "Unable to create input source";
    pub const MOUSE_MONITOR: &str = "Mouse monitoring unavailable. Retry input monitoring.";
    pub const INVALID_LAYOUT: &str = "Invalid key layout";
    pub const ACTIVE_PRESET: &str = "Missing active preset";
    pub const INVALID_STYLE: &str = "Invalid appearance";
    pub const CHECKPOINT: &str = "Session checkpoint mismatch";
    pub const SESSION_METADATA: &str = "Invalid session metadata";
    pub const INVALID_SESSION: &str = "Invalid session";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_formats_input_units_and_time_ranges() {
        assert_eq!(history::summary(false, 0, None), "0 presses     Peak —");
        assert_eq!(
            history::summary(true, 12, Some((65, 4))),
            "12 clicks     Peak 4/s at 01:05"
        );
        assert_eq!(
            history::selection(false, Some((59, 61)), 7, 3),
            "00:59 – 01:01   ·   7 presses   ·   3 keys"
        );
        assert_eq!(
            history::selection(true, None, 8, 2),
            "All seconds   ·   8 clicks   ·   2 buttons"
        );
    }

    #[test]
    fn titles_preserve_user_names_and_physical_key_labels() {
        let name = "D/F · {KPS}";
        assert_eq!(editor::window_title(name), "rskeyviewer · D/F · {KPS}");
        assert_eq!(style::key_title("R ⇧"), "Key style · R ⇧");
    }
}
