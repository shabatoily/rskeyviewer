// macOS 가상 키 코드 순서. 현재 입력 언어와 독립적인 물리 위치 표기
pub fn name(code: u16) -> &'static str {
    const NAMES: [&str; crate::layout::INPUTS] = [
        "A", "S", "D", "F", "H", "G", "Z", "X", "C", "V", "§", "B", "Q", "W", "E", "R", "Y", "T",
        "1", "2", "3", "4", "6", "5", "=", "9", "7", "-", "8", "0", "]", "O", "U", "[", "I", "P",
        "Return", "L", "J", "'", "K", ";", "\\", ",", "/", "N", "M", ".", "Tab", "Space", "`",
        "Delete", "", "Esc", "R ⌘", "L ⌘", "L ⇧", "Caps", "L ⌥", "L ⌃", "R ⇧", "R ⌥", "R ⌃", "Fn",
        "F17", "N .", "", "N *", "", "N +", "", "Clear", "Vol+", "Vol-", "Mute", "N /", "N ↵", "",
        "N -", "F18", "F19", "N =", "N 0", "N 1", "N 2", "N 3", "N 4", "N 5", "N 6", "N 7", "F20",
        "N 8", "N 9", "¥", "_", "N ,", "F5", "F6", "F7", "F3", "F8", "F9", "英数", "F11", "かな",
        "F13", "F16", "F14", "", "F10", "", "F12", "", "F15", "Help", "Home", "PgUp", "Del", "F4",
        "End", "F2", "PgDn", "F1", "←", "→", "↓", "↑", "", "LMB", "RMB", "MMB", "MB4", "MB5",
    ];
    NAMES.get(code as usize).copied().unwrap_or("")
}
