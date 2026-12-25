#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod diagnostics;
#[cfg(target_os = "macos")]
mod render;
#[cfg(target_os = "macos")]
fn main() {
    if std::env::var_os("MOTE_BARS").is_some() {
        if let Err(e) = probe::colors() {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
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
    if matches!(
        std::env::var("MOTE_RENDERER").as_deref(),
        Ok("gpui-metal" | "mtk-metal" | "mtk")
    ) {
        if let Err(e) = probe::run() {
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
#[cfg(target_os = "macos")]
mod player;

#[cfg(target_os = "macos")]
mod probe;

#[cfg(target_os = "macos")]
mod metal;
