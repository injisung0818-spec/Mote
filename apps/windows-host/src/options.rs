use std::{collections::HashSet, path::PathBuf, time::Duration};

pub struct Options {
    pub limit: Duration,
    pub encode: Option<Settings>,
}

#[derive(Debug)]
pub struct Settings {
    pub size: Option<(u32, u32)>,
    pub fps: u32,
    pub kbps: u32,
    pub gop: u32,
    pub preset: u32,
    pub ultra: bool,
    pub output: Option<PathBuf>,
}

pub const USAGE: &str = "사용법: mote-capture --primary <초(1~600)> [--encode [--codec h264] [--size 1920x1080|2560x1440] [--fps 30|60] [--bitrate kbps] [--gop 프레임] [--preset p1|p2|p3|p4] [--tuning ll|ull] [--output 파일.h264]]";

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, &'static str> {
    if args.next().as_deref() != Some("--primary") {
        return Err("주 모니터를 명시하세요.");
    }
    let seconds = args
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|n| (1..=600).contains(n))
        .ok_or("시간은 1~600초입니다.")?;
    let limit = Duration::from_secs(seconds);
    match args.next().as_deref() {
        None => {
            return Ok(Options {
                limit,
                encode: None,
            });
        }
        Some("--encode") => {}
        _ => return Err("인코딩 옵션은 --encode 뒤에 지정하세요."),
    }
    let mut config = Settings {
        size: None,
        fps: 60,
        kbps: 12000,
        gop: 0,
        preset: 3,
        ultra: true,
        output: None,
    };
    let mut seen = HashSet::new();
    while let Some(key) = args.next() {
        if !seen.insert(key.clone()) {
            return Err("중복 옵션입니다.");
        }
        let value = args.next().ok_or("옵션 값이 빠졌습니다.")?;
        match (key.as_str(), value.as_str()) {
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
    if config.gop == 0 {
        config.gop = config.fps * 2;
    }
    Ok(Options {
        limit,
        encode: Some(config),
    })
}
