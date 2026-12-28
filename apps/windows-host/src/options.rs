use std::{collections::HashSet, path::PathBuf, time::Duration};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    #[default]
    Auto,
    Bgra,
    Nv12,
}

pub struct Options {
    pub trace: bool,
    pub min_update_ms: Option<u32>,
    pub nvidia: bool,
    pub warmup: Duration,
    pub profile: bool,
    pub limit: Duration,
    pub encode: Option<Settings>,
}

#[derive(Debug)]
pub struct Settings {
    pub phase: bool,
    pub tolerant: bool,
    pub legacy: bool,
    pub direct_view: bool,
    pub format: Format,
    pub size: Option<(u32, u32)>,
    pub fps: u32,
    pub kbps: u32,
    pub gop: u32,
    pub preset: u32,
    pub ultra: bool,
    pub output: Option<PathBuf>,
}

pub const USAGE: &str = "사용법: mote-capture --primary <초(1~600 또는 1800)> [--warmup 초] [--profile] [--wgc-trace] [--nvidia] [--min-update-ms 0|8|16] [--encode [--legacy|--tolerant|--phase] [--direct-view] [--input auto|bgra|nv12] [--codec h264] [--size 1920x1080|2560x1440] [--fps 30|60] [--bitrate kbps] [--gop 프레임] [--preset p1|p2|p3|p4] [--tuning ll|ull] [--output 파일.h264]]";

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, &'static str> {
    if args.next().as_deref() != Some("--primary") {
        return Err("주 모니터를 명시하세요.");
    }
    let seconds = args
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|n| (1..=600).contains(n) || *n == 1800)
        .ok_or("시간은 1~600 또는 1800초입니다.")?;
    let limit = Duration::from_secs(seconds);
    let mut warmup = Duration::ZERO;
    let mut profile = false;
    let mut trace = false;
    let mut min_update_ms = None;
    let mut nvidia = false;
    let mut seen = HashSet::new();
    loop {
        let Some(key) = args.next() else {
            return Ok(Options {
                limit,
                warmup,
                profile,
                trace,
                min_update_ms,
                nvidia,
                encode: None,
            });
        };
        if !seen.insert(key.clone()) {
            return Err("중복 옵션입니다.");
        }
        match key.as_str() {
            "--min-update-ms" => {
                min_update_ms = Some(match args.next().as_deref() {
                    Some("0") => 0,
                    Some("8") => 8,
                    Some("16") => 16,
                    _ => return Err("WGC 최소 간격은 0, 8, 16 ms만 실험합니다."),
                });
            }
            "--nvidia" => nvidia = true,
            "--wgc-trace" => {
                trace = true;
                profile = true;
            }
            "--profile" => profile = true,
            "--warmup" => {
                warmup = Duration::from_secs(
                    args.next()
                        .and_then(|s| s.parse().ok())
                        .filter(|n| (1..=60).contains(n))
                        .ok_or("준비 시간은 1~60초입니다.")?,
                )
            }
            "--encode" => break,
            _ => return Err("공통 옵션 뒤에 --encode와 인코딩 옵션을 지정하세요."),
        }
    }
    let mut config = Settings {
        phase: false,
        tolerant: false,
        legacy: false,
        direct_view: false,
        format: Format::Auto,
        size: None,
        fps: 60,
        kbps: 12000,
        gop: 0,
        preset: 3,
        ultra: true,
        output: None,
    };

    while let Some(key) = args.next() {
        if !seen.insert(key.clone()) {
            return Err("중복 옵션입니다.");
        }
        match key.as_str() {
            "--phase" => {
                config.phase = true;
                continue;
            }
            "--tolerant" => {
                config.tolerant = true;
                continue;
            }
            "--legacy" => {
                config.legacy = true;
                continue;
            }
            "--direct-view" => {
                config.direct_view = true;
                continue;
            }
            _ => {}
        }
        let value = args.next().ok_or("옵션 값이 빠졌습니다.")?;
        match (key.as_str(), value.as_str()) {
            ("--input", "auto") => config.format = Format::Auto,
            ("--input", "bgra") => config.format = Format::Bgra,
            ("--input", "nv12") => config.format = Format::Nv12,
            ("--codec", "h264") => {}
            ("--size", "1920x1080") => config.size = Some((1920, 1080)),
            ("--size", "2560x1440") => config.size = Some((2560, 1440)),
            ("--fps", "30") => config.fps = 30,
            ("--fps", "60") => config.fps = 60,
            ("--bitrate", _) => {
                config.kbps = value
                    .parse()
                    .ok()
                    .filter(|n| (100..=200_000).contains(n))
                    .ok_or("비트레이트 범위는 100~200000 kbps입니다.")?
            }
            ("--gop", _) => {
                config.gop = value
                    .parse()
                    .ok()
                    .filter(|n| (1..=600).contains(n))
                    .ok_or("GOP는 1~600 프레임입니다.")?
            }
            ("--preset", "p1" | "p2" | "p3" | "p4") => {
                config.preset = u32::from(value.as_bytes()[1] - b'0')
            }
            ("--tuning", "ll") => config.ultra = false,
            ("--tuning", "ull") => config.ultra = true,
            ("--output", path)
                if path.ends_with(".h264")
                    && !path.starts_with("--")
                    && !path.contains(['/', '\\', ':'])
                    && path.len() > 5 =>
            {
                config.output = Some(PathBuf::from(path));
            }
            _ => return Err("지원하지 않는 옵션 또는 값입니다."),
        }
    }
    if [config.legacy, config.tolerant, config.phase]
        .into_iter()
        .filter(|v| *v)
        .count()
        > 1
    {
        return Err("FPS 제한기는 하나만 지정하세요.");
    }
    if config.gop == 0 {
        config.gop = config.fps * 2;
    }
    Ok(Options {
        limit,
        warmup,
        profile,
        trace,
        min_update_ms,
        nvidia,
        encode: Some(config),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_interval_is_explicit_and_independent_of_encoder() {
        let trace = parse(
            "--primary 31 --wgc-trace"
                .split_whitespace()
                .map(String::from),
        )
        .unwrap();
        assert!(trace.profile && trace.trace && trace.min_update_ms.is_none());
        let read =
            |args: &str| parse(args.split_whitespace().map(String::from)).map(|o| o.min_update_ms);
        assert_eq!(read("--primary 31 --profile"), Ok(None));
        for ms in [0, 8, 16] {
            for suffix in ["", " --encode --fps 60"] {
                assert_eq!(
                    read(&format!("--primary 31 --min-update-ms {ms}{suffix}")),
                    Ok(Some(ms))
                );
            }
        }
        for bad in ["", "-1", "1", "17", "8 --min-update-ms 0"] {
            assert!(read(&format!("--primary 31 --min-update-ms {bad}")).is_err());
        }
    }
}
