use std::{process::ExitCode, time::Duration};

#[cfg(windows)]
mod capture;
#[cfg(any(windows, test))]
mod metrics;

fn duration(mut args: impl Iterator<Item = String>) -> Option<Duration> {
    if args.next()?.as_str() != "--primary" {
        return None;
    }
    let seconds = args.next()?.parse::<u64>().ok()?;
    (args.next().is_none() && (1..=600).contains(&seconds)).then(|| Duration::from_secs(seconds))
}

#[cfg(not(windows))]
fn run(_: Duration) -> Result<(), Box<dyn std::error::Error>> {
    Err("Windows 대화형 데스크톱에서만 캡처할 수 있습니다.".into())
}

#[cfg(windows)]
fn run(limit: Duration) -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "주 모니터를 최대 {}초 동안 캡처합니다. Ctrl+C로 중지합니다.",
        limit.as_secs()
    );
    let mut previous = None;
    capture::run(limit, |frame| {
        let info = (frame.width, frame.height, frame.format);
        if previous != Some(info) {
            println!(
                "{}x{} BGRA8_UNORM (DXGI {})",
                frame.width, frame.height, frame.format.0
            );
            previous = Some(info);
        }
        // 실제 텍스처는 이 호출 안에서만 사용한다. 픽셀을 읽거나 저장하지 않는다.
        let _texture = frame.texture;
    })
}

fn main() -> ExitCode {
    let Some(limit) = duration(std::env::args().skip(1)) else {
        eprintln!("사용법: mote-capture --primary <초(1~600)>");
        return ExitCode::from(2);
    };
    match run(limit) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("캡처 실패: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &str) -> Option<Duration> {
        duration(input.split_whitespace().map(String::from))
    }

    #[test]
    fn requires_explicit_target_and_bounded_duration() {
        for input in [
            "",
            "10",
            "--primary",
            "--all 1",
            "--primary 0",
            "--primary 601",
            "--primary -1",
            "--primary 2 extra",
        ] {
            assert_eq!(parse(input), None);
        }
        for seconds in [1, 600] {
            assert_eq!(
                parse(&format!("--primary {seconds}")),
                Some(Duration::from_secs(seconds))
            );
        }
    }
}
