#[cfg(target_os = "macos")]
mod annex;
#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod decoder;
#[cfg(target_os = "macos")]
mod diagnostics;
#[cfg(target_os = "macos")]
mod metal;
#[cfg(target_os = "macos")]
mod player;
#[cfg(target_os = "macos")]
mod probe;
#[cfg(target_os = "macos")]
mod render;

#[cfg(target_os = "macos")]
fn run() -> annex::Result<()> {
    use std::env::{var, var_os};
    if let Some(path) = var_os("MOTE_COMPARE") {
        return probe::compare(std::path::Path::new(&path));
    }
    if var_os("MOTE_BARS").is_some() {
        return probe::colors();
    }
    if let Some(path) = var_os("MOTE_DECODE") {
        let pixel = if var_os("MOTE_VIDEO_RANGE").is_some() {
            decoder::VIDEO
        } else {
            decoder::FULL
        };
        return decoder::throughput(std::path::Path::new(&path), pixel);
    }
    match var("MOTE_RENDERER").as_deref() {
        Ok("gpui-metal" | "mtk-metal" | "mtk") => return probe::run(),
        Ok("gpui" | "integrated") | Err(_) => {}
        _ => return Err("렌더러 이름 오류"),
    }
    if var_os("MOTE_H264").is_some() {
        if !matches!(var("MOTE_FPS").as_deref(), Ok("30" | "60")) {
            return Err("파일 재생에는 MOTE_FPS=30 또는 60이 필요합니다");
        }
        if var_os("MOTE_VIDEO_RANGE").is_some() && var("MOTE_RENDERER").as_deref() == Ok("gpui") {
            return Err("GPUI는 420f만 지원합니다");
        }
        if let Ok(seconds) = var("MOTE_SECONDS")
            && !matches!(seconds.parse::<u64>(), Ok(1..=86400))
        {
            return Err("측정 시간 오류");
        }
    }
    app::run();
    Ok(())
}
#[cfg(target_os = "macos")]
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("이 시제품은 macOS 전용입니다.")
}
