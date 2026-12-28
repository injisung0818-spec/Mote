//! 입력 PTS만 재생한다. GPU 처리 시간과 실제 제출 시각은 실기 로그에서 확인한다.
use mote_capture::stream::Pacer;

const SECOND: u64 = 10_000_000;

fn regular(hz: u64) -> Vec<u64> {
    (0..31 * hz).map(|i| i * SECOND / hz).collect()
}

fn replay(name: &str, mut pacer: Pacer, input: &[u64]) -> Vec<u64> {
    let selected: Vec<_> = input
        .iter()
        .copied()
        .filter(|&pts| pacer.accept(pts, 60))
        .collect();
    let mut gaps: Vec<_> = selected.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_unstable();
    let n = selected.len();
    let ms = |p: usize| gaps[(gaps.len() * p).div_ceil(100) - 1] as f64 / 10_000.;
    let mean = (selected[n - 1] - selected[0]) as f64 / (n - 1) as f64 / 10_000.;
    println!(
        "{name} {n}/{} 평균·p50·p95·p99·최대(ms) {mean:.4}/{:.4}/{:.4}/{:.4}/{:.4}",
        input.len(),
        ms(50),
        ms(95),
        ms(99),
        ms(100)
    );
    selected
}

#[test]
fn default_resets_after_every_third_input_at_72hz() {
    let pts = regular(72);
    let out = replay("기본 72", Pacer::default(), &pts);
    assert_eq!(out.len(), 1488);
    assert_eq!(
        out,
        pts.chunks_exact(3)
            .flat_map(|c| &c[..2])
            .copied()
            .collect::<Vec<_>>()
    );
}

#[test]
fn default_rate_baselines() {
    for (hz, expected) in [(144, 1860), (120, 1860), (60, 1860), (48, 1488)] {
        assert_eq!(
            replay(&format!("기본 {hz}"), Pacer::default(), &regular(hz)).len(),
            expected
        );
    }
}

// 로컬 실측 로그는 저장소에 포함하지 않는다. 준비 구간 이후 첫 PTS에서 다시 시작한다.
#[test]
#[ignore = "RTX 3050 Refresh 원본 로그 디렉터리가 필요합니다"]
fn recorded_refresh() {
    let dir = std::path::PathBuf::from(std::env::var_os("MOTE_REFRESH_LOGS").unwrap());
    for (mode, n, expected) in [
        ("default", 1860, 1860),
        ("8", 2233, 1490),
        ("0", 4462, 1860),
    ] {
        let log = std::fs::read_to_string(dir.join(format!("1-q60-{mode}.log"))).unwrap();
        let pts: Vec<u64> = log
            .lines()
            .filter(|l| l.starts_with("WGC_TRACE,") && !l.starts_with("WGC_TRACE,index,"))
            .map(|l| l.split(',').nth(4).unwrap().parse().unwrap())
            .collect();
        assert_eq!(pts.len(), n);
        assert_eq!(
            replay(&format!("기본 {mode}ms"), Pacer::default(), &pts).len(),
            expected
        );
    }
}

fn irregular() -> Vec<u64> {
    // 144 Hz 디스플레이에 맞춰 2·3주기 간격을 섞는다.
    (0..1860).map(|i| (i * 144 / 60) * SECOND / 144).collect()
}

fn stalled() -> Vec<u64> {
    // 10초 시점에 200 ms 공백 후 몇 프레임이 몰린다.
    let mut pts = regular(60);
    for (i, t) in pts[600..612].iter_mut().enumerate() {
        *t = 102 * SECOND / 10 + i as u64 * 100;
    }
    pts.remove(612);
    pts
}

#[test]
fn default_jitter_stall_and_stale_baselines() {
    for (label, input) in [("혼합", irregular()), ("공백", stalled())] {
        let out = replay(label, Pacer::default(), &input);
        assert!(out.windows(2).all(|w| w[0] < w[1]));
    }
    let input = regular(60);
    let dirty: Vec<_> = input
        .iter()
        .flat_map(|&t| [t, t, t.saturating_sub(1)])
        .collect();
    assert_eq!(replay("중복·역행", Pacer::default(), &dirty), input);
}
