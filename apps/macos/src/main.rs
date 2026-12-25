#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod diagnostics;
#[cfg(target_os = "macos")]
mod render;
#[cfg(target_os = "macos")]
fn main() {
    app::run()
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("이 시제품은 macOS 전용입니다.")
}
#[cfg(target_os = "macos")]
mod annex;
