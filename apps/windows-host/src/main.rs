use mote_capture::options::{Options, USAGE, parse};
use std::process::ExitCode;

#[cfg(windows)]
mod capture;
#[cfg(any(windows, test))]
mod metrics;
#[cfg(all(windows, target_arch = "x86_64"))]
mod pipeline;

#[cfg(not(windows))]
fn run(_: Options) -> Result<(), Box<dyn std::error::Error>> {
    Err("Windows 대화형 데스크톱에서만 캡처할 수 있습니다.".into())
}

#[cfg(windows)]
fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "주 모니터를 최대 {}초 동안 캡처합니다. Ctrl+C로 중지합니다.",
        (options.limit + options.warmup).as_secs()
    );
    capture::run(options)
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let encoding = options.encode.is_some();
    let code = match run(options) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("캡처 진단 실패: {error}");
            if encoding { 3 } else { 1 }
        }
    };
    if encoding {
        println!("종료 코드: {code}");
    }
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    fn parse(input: &str) -> Option<Duration> {
        super::parse(input.split_whitespace().map(String::from))
            .ok()
            .map(|o| o.limit)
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
