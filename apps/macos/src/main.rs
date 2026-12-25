#[cfg(target_os = "macos")]
fn main() {
    gpui_platform::application().run(|cx| {
        cx.activate(true);
    });
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("이 시제품은 macOS 전용입니다.");
}
