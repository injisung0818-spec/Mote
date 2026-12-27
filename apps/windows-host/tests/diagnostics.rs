use mote_capture::{
    options::{Options, parse},
    stream::{EncodedFrame, Output, Pacer, Timing},
};
use std::{fs, io, time::Duration};

fn cli(args: &str) -> Result<Options, &'static str> {
    parse(args.split_whitespace().map(str::to_owned))
}

#[test]
fn capture_does_not_enable_encoding_or_saving() {
    assert!(cli("--primary 30").unwrap().encode.is_none());
    assert!(cli("--primary 30 --output test.h264").is_err());
    let c = cli("--primary 60 --encode").unwrap().encode.unwrap();
    assert!(c.output.is_none() && c.size.is_none() && c.ultra);
    assert_eq!((c.fps, c.gop, c.kbps, c.preset), (60, 120, 12000, 3));
}

#[test]
fn parses_explicit_settings() {
    let c = cli("--primary 60 --encode --codec h264 --size 1920x1080 --fps 30 --bitrate 9000 --preset p4 --tuning ll --output sample.h264").unwrap().encode.unwrap();
    assert_eq!(c.size, Some((1920, 1080)));
    assert_eq!((c.fps, c.gop, c.kbps, c.preset), (30, 60, 9000, 4));
    assert!(!c.ultra);
    assert_eq!(c.output.unwrap().to_str(), Some("sample.h264"));
}

#[test]
fn rejects_unsafe_or_invalid_settings() {
    for suffix in [
        "--fps 0",
        "--fps 60 --fps 30",
        "--gop 0",
        "--bitrate 4294967295",
        "--size 1x1",
        "--codec hevc",
        "--preset p7",
        "--tuning hq",
        "--output",
        "--output x.mp4",
        "--output ../a.h264",
        r"--output \\host\dir\a.h264",
        "--output x:stream.h264",
    ] {
        assert!(
            cli(&format!("--primary 1 --encode {suffix}")).is_err(),
            "{suffix}"
        );
    }
}

#[test]
fn one_sample_per_slot_without_duplication() {
    let mut p = Pacer::default();
    for i in 0..60 {
        let t = 777 + i * 10_000_000 / 60;
        assert!(p.accept(t, 60));
        assert!(!p.accept(t, 60));
    }
    assert!(!p.accept(0, 60));
    assert!(p.accept(50_000_000, 60));
    let mut p = Pacer::default();
    assert_eq!(
        (0..120)
            .filter(|i| p.accept(i * 10_000_000 / 120, 30))
            .count(),
        30
    );
}

#[test]
fn nearest_rank_and_milliseconds() {
    let mut times = Timing::default();
    assert!(times.summary().is_none());
    for i in (1..=100).rev() {
        times.record(Duration::from_millis(i));
    }
    assert_eq!(times.summary(), Some([50.5, 50.0, 95.0, 100.0]));
}

// NAL 경계와 타입 검사만을 위한 합성 바이트다. 디코딩 가능한 영상은 아니다.
const FIRST: &[u8] = &[0, 0, 0, 1, 0x67, 42, 0, 0, 1, 0x68, 2, 0, 0, 1, 0x65, 4];
const NEXT: &[u8] = &[0, 0, 1, 0x41, 9];

fn frame(data: &[u8], pts: u64, keyframe: bool) -> EncodedFrame<'_> {
    EncodedFrame {
        index: pts.saturating_sub(1) as u32,
        size: (1920, 1080),
        ready: std::time::Instant::now(),
        data,
        pts,
        keyframe,
    }
}

#[test]
fn checks_headers_and_monotonic_pts() {
    let mut output = Output::open(None).unwrap();
    for bad in [
        NEXT,
        &FIRST[6..],
        &FIRST[..11],
        &FIRST[1..13],
        &[0, 0, 1, 0x80],
        &[1, 2, 3],
    ] {
        assert!(output.push(frame(bad, 1, true)).is_err());
    }
    assert!(output.push(frame(FIRST, 1, false)).is_err());
    output.push(frame(FIRST, 1, true)).unwrap();
    let mut duplicate = frame(NEXT, 1, false);
    duplicate.index = 1;
    assert!(output.push(duplicate).is_err());
    output.push(frame(NEXT, 2, false)).unwrap();
    assert_eq!((output.frames, output.idrs), (2, 1));
    output.finish().unwrap();
}

#[test]
fn only_writes_explicit_output_and_never_overwrites() {
    let path = std::env::temp_dir().join(format!("mote-test-{}.h264", std::process::id()));
    let mut output = Output::open(Some(&path)).unwrap();
    output.push(frame(FIRST, 1, true)).unwrap();
    output.finish().unwrap();
    drop(output);
    assert!(matches!(Output::open(Some(&path)),Err(e) if e.kind()==io::ErrorKind::AlreadyExists));
    assert_eq!(fs::read(&path).unwrap(), FIRST);
    fs::remove_file(path).unwrap();
}

#[test]
fn boundary_jitter_and_stalls_do_not_create_catchup_frames() {
    for fps in [30, 60] {
        let mut pacer = Pacer::default();
        let mut old = Pacer::legacy();
        let mut baseline = 0;
        for i in 0..600u64 {
            let t = 10_000 + i * 10_000_000 / u64::from(fps) + if i % 2 == 0 { 8000 } else { 0 };
            assert!(pacer.accept(t, fps));
            assert!(!pacer.accept(t, fps));
            baseline += u32::from(old.accept(t, fps));
        }
        assert_eq!(baseline, 300);
        assert!(pacer.accept(500_000_000, fps));
        assert!(!pacer.accept(500_000_010, fps));
        assert!(!pacer.accept(1, fps));
    }
}

#[test]
fn explicit_benchmark_options() {
    let o = cli("--primary 1800 --warmup 5 --profile --encode --input nv12 --direct-view --legacy")
        .unwrap();
    assert_eq!(o.warmup.as_secs(), 5);
    assert!(o.profile);
    let e = o.encode.unwrap();
    assert!(e.direct_view && e.legacy);
    assert_eq!(e.format, mote_capture::options::Format::Nv12);
    for bad in [
        "--warmup 0",
        "--profile --profile",
        "--encode --input x",
        "--encode --legacy --legacy",
    ] {
        assert!(cli(&format!("--primary 1 {bad}")).is_err())
    }
}

#[test]
fn invalid_packet_is_never_written_and_finish_releases_file() {
    let path = std::env::temp_dir().join(format!("mote-close-{}.h264", std::process::id()));
    {
        let mut out = Output::open(Some(&path)).unwrap();
        out.push(frame(FIRST, 1, true)).unwrap();
        assert!(out.push(frame(&[0, 0, 1], 2, false)).is_err());
        assert_eq!(out.frames, 1);
        out.finish().unwrap();
    }
    assert_eq!(fs::read(&path).unwrap(), FIRST);
    fs::remove_file(path).unwrap();
}

#[test]
fn fractional_refresh_and_double_rate_do_not_duplicate() {
    for fps in [30, 60] {
        let mut pacer = Pacer::default();
        let count = (0..6000_u64)
            .filter(|i| pacer.accept(i * 10_010_000 / 60, fps))
            .count();
        assert!((count as i32 - 100 * fps as i32).abs() <= 5);
    }
}

#[test]
fn rejects_reordered_or_resized_au_before_consumption() {
    let mut output = Output::default();
    output.push(frame(FIRST, 1, true)).unwrap();
    let mut wrong = frame(NEXT, 2, false);
    wrong.index = 2;
    assert!(output.push(wrong).is_err());
    let mut resized = frame(NEXT, 2, false);
    resized.size = (2560, 1440);
    assert!(output.push(resized).is_err());
    assert_eq!(output.frames, 1);
    output.push(frame(NEXT, 2, false)).unwrap();
}

#[test]
fn paired_pacing_replays_the_same_clock_and_excludes_warmup() {
    use mote_capture::stream::Comparison;
    for fps in [30, 60] {
        let mut replay = Comparison::default();
        for i in 0..=600u64 {
            let pts = i * 10_000_000 / fps as u64
                + if i % 2 == 0 {
                    3_000_000 / fps as u64
                } else {
                    0
                };
            replay.observe(pts, fps, i > 0);
            replay.observe(pts, fps, i > 0);
        }
        assert_eq!(replay.counts(), [300, 300, 600]);
        assert_eq!((replay.gained, replay.lost), (300, 0));
    }
}
#[test]
fn tolerant_does_not_burst_after_a_gap_or_exceed_rate_budget() {
    for fps in [30, 60] {
        let mut limiter = Pacer::tolerant();
        for i in 0..100 {
            let count = (0..144)
                .filter(|k| limiter.accept(i * 10_000_000 + k * 10_000_000 / 144, fps))
                .count();
            assert_eq!(count, fps as usize);
        }
        assert!(limiter.accept(2_000_000_000, fps));
        assert!(!limiter.accept(2_000_000_010, fps));
        assert!(!limiter.accept(2_000_000_000, fps));
    }
    assert!(cli("--primary 31 --encode --legacy --tolerant").is_err());
    assert!(cli("--primary 31 --nvidia").unwrap().nvidia);
}

#[test]
fn quantized_144hz_pts_with_59_5fps_supply() {
    use mote_capture::stream::Comparison;
    let mut replay = Comparison::default();
    // 31초 동안 59.5 Hz 공급을 가정하고 이전 144 Hz 경계에 맞춘 합성 시각이다.
    for i in 0..1844_u64 {
        let refresh = i * 288 / 119;
        replay.observe(refresh * 10_000_000 / 144, 60, true);
    }
    assert_eq!(replay.counts(), [1652, 1782, 1844]);
}
