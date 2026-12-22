mod keys;
mod layout;
#[cfg(target_os = "macos")]
mod logging;
mod messages;
#[cfg(target_os = "macos")]
#[path = "platform/macos/mod.rs"]
mod platform;
mod presets;
mod stats;
mod storage;

#[cfg(target_os = "macos")]
fn main() -> Result<(), &'static str> {
    objc2::rc::autoreleasepool(|_| platform::run())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Only macOS is supported at this stage.");
}
