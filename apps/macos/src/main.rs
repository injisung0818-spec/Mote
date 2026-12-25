#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod diagnostics;
#[cfg(target_os = "macos")]
mod render;
#[cfg(target_os = "macos")]
fn main() {
    if let Some(path) = std::env::var_os("MOTE_DECODE") {
        let pixel = if std::env::var_os("MOTE_VIDEO_RANGE").is_some() {
            decoder::VIDEO
        } else {
            decoder::FULL
        };
        if let Err(e) = decoder::throughput(std::path::Path::new(&path), pixel) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    app::run()
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("이 시제품은 macOS 전용입니다.")
}
#[cfg(target_os = "macos")]
mod annex;

#[cfg(target_os = "macos")]
mod decoder;
