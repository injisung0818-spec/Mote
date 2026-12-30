use crate::capture::Frame;
use mote_capture::{
    gpu::Input,
    nvenc,
    options::Settings,
    profile::{Point, Times},
    stream::{Comparison, EncodedFrame, Output, Pacer},
};
use rusty_nvenc::{Encoder, TextureFrame};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default, Copy, Clone)]
struct Sample {
    point: Point,
    index: u32,
    idr: bool,
    prepare: Duration,
    submit: Duration,
    wait: Duration,
}
impl Sample {
    fn total(self) -> Duration {
        self.prepare + self.submit + self.wait
    }
    fn report(self, label: &str) {
        self.point.print(label);
        println!(
            "제출 번호 {} IDR {} | 입력 준비 {:?} 제출 {:?} 대기·Lock {:?} 합계 {:?}",
            self.index,
            self.idr,
            self.prepare,
            self.submit,
            self.wait,
            self.total()
        );
    }
}

// 두 실제 제출의 PTS 간격과 CPU 제출 간격을 함께 보존한다.
// 직전 WGC 프레임은 제한기에 의해 제출되지 않았을 수 있다.
#[derive(Clone, Copy)]
struct Submission {
    at: Instant,
    pts: u64,
    prepare: Duration,
    wait: Duration,
    index: u32,
}

#[derive(Default)]
struct Extremes {
    previous: Option<Submission>,
    shortest: Option<(Submission, Submission)>,
    longest: Option<(Submission, Submission)>,
}

impl Extremes {
    fn record(&mut self, now: Submission) -> Option<Duration> {
        let prev = self.previous.replace(now)?;
        let gap = now.at - prev.at;
        if self.shortest.is_none_or(|(a, b)| gap < b.at - a.at) {
            self.shortest = Some((prev, now));
        }
        if self.longest.is_none_or(|(a, b)| gap > b.at - a.at) {
            self.longest = Some((prev, now));
        }
        Some(gap)
    }

    fn report(&self) {
        for (name, pair) in [("최단", self.shortest), ("최장", self.longest)] {
            if let Some((a, b)) = pair {
                println!(
                    "{name} 제출 간격 {:?} | 번호 {}→{} | 선택 PTS 간격 {:.4} ms | 입력 준비 {:?}→{:?} | 직전 대기·Lock {:?}",
                    b.at - a.at,
                    a.index,
                    b.index,
                    (b.pts - a.pts) as f64 / 10_000.,
                    a.prepare,
                    b.prepare,
                    a.wait
                );
            }
        }
    }
}

// 같은 D3D11 입력을 다시 쓰기 전에 등록 슬롯 전체가 반환돼야 한다.
// 단순히 빈 슬롯 하나가 있다는 사실만으로는 이전 텍스처의 반환을 보장하지 못한다.
fn check_slots(capacity: usize, free: usize, expected_busy: usize) -> Result<()> {
    if capacity == 0 || capacity.checked_sub(free) != Some(expected_busy) {
        return Err(format!(
            "NVENC 입력 수명 불일치: 전체 {capacity}, 가용 {free}, 예상 점유 {expected_busy}"
        )
        .into());
    }
    Ok(())
}

pub struct Pipeline {
    peak: Sample,
    slow_submit: Sample,
    // 먼저 인코더를 내려 매핑과 등록을 해제한 다음 입력 텍스처를 해제한다.
    encoder: Encoder,
    capacity: usize,
    peak_busy: usize,
    input: Input,
    output: Output,
    pacer: Pacer,
    comparison: Comparison,
    size: (u32, u32),
    fps: u32,
    skipped: u64,
    profile: bool,
    skipped_duplicate: u64,
    last_pts: Option<u64>,
    warm_frames: u64,
    warm_bytes: u64,
    warm_idrs: u64,
    sent: u64,
    extremes: Extremes,
    submit_intervals: Times,
    short_intervals: u64,
    locked: u64,
    decision: Times,
    prepare: Times,
    submit: Times,
    lock: Times,
    unlock: Times,
    consumer: Times,
    complete: Times,
}

impl Pipeline {
    pub fn new(
        device: &ID3D11Device,
        size: (u32, u32),
        settings: &Settings,
        profile: bool,
    ) -> Result<Self> {
        let target = settings.size.unwrap_or(size);
        if size.0 as u64 * target.1 as u64 != size.1 as u64 * target.0 as u64 {
            return Err("화면 왜곡을 피하려면 16:9 모니터 모드를 사용하세요.".into());
        }
        let (encoder, gpu) = nvenc::open(device, settings, target)?;
        let input = Input::new(
            device,
            &gpu,
            size,
            target,
            encoder.pixel_format(),
            settings.fps,
            (profile, settings.direct_view),
        )?;
        let output = Output::open(settings.output.as_deref())
            .map_err(|e| format!("출력 파일 생성 실패 (기존 파일은 덮어쓰지 않습니다): {e}"))?;
        println!(
            "FPS 제한 {} | 직접 영상 입력 뷰 요청 {}",
            if settings.legacy {
                "기존"
            } else if settings.phase {
                "위상 유지 25%"
            } else if settings.tolerant {
                "완화 45%"
            } else {
                "시각 보정 25%"
            },
            settings.direct_view
        );
        Ok(Self {
            peak: Sample::default(),
            slow_submit: Sample::default(),
            capacity: encoder.free_slots(),
            peak_busy: 0,
            encoder,
            input,
            output,
            comparison: Comparison::default(),
            pacer: if settings.legacy {
                Pacer::legacy()
            } else if settings.phase {
                Pacer::phase()
            } else if settings.tolerant {
                Pacer::tolerant()
            } else {
                Pacer::default()
            },
            size: target,
            fps: settings.fps,
            skipped: 0,
            profile,
            skipped_duplicate: 0,
            last_pts: None,
            warm_frames: 0,
            warm_bytes: 0,
            warm_idrs: 0,
            sent: 0,
            extremes: Extremes::default(),
            submit_intervals: Times::default(),
            short_intervals: 0,
            locked: 0,
            decision: Times::default(),
            prepare: Times::default(),
            submit: Times::default(),
            lock: Times::default(),
            unlock: Times::default(),
            consumer: Times::default(),
            complete: Times::default(),
        })
    }

    pub fn process(&mut self, frame: Frame<'_>) -> Result<()> {
        let pts = frame.pts;
        let measured = frame.measured;
        let detail = measured && self.profile;
        let decision = Instant::now();
        let stale = self.last_pts.is_some_and(|prev| pts <= prev);
        let accept = !stale && self.pacer.accept(pts, self.fps);
        if !stale {
            self.last_pts = Some(pts)
        }
        if detail {
            self.decision.record(decision.elapsed())
        }
        if self.profile {
            self.comparison.observe(pts, self.fps, measured)
        }
        if !accept {
            if measured {
                if stale {
                    self.skipped_duplicate += 1
                } else {
                    self.skipped += 1
                }
            }
            return Ok(());
        }
        check_slots(self.capacity, self.encoder.free_slots(), 0)?;
        // 진단 바이너리에서만 첫 측정 제출 직전까지의 준비 구간을 버린다.
        #[cfg(feature = "driver-timing")]
        if measured && self.sent == 0 {
            rusty_nvenc::probe::reset();
        }
        let start = Instant::now();
        let texture = self.input.prepare(frame.texture, measured, detail)?;
        let mut input = TextureFrame::new(texture, pts);
        input.force_keyframe = self.output.frames == 0;
        let submit = Instant::now();
        self.encoder
            .send_texture(&input)
            .map_err(|e| format!("NVENC 제출 실패: {e}"))?;
        let sent = Instant::now();
        let free = self.encoder.free_slots();
        check_slots(self.capacity, free, 1)?;
        if measured {
            self.peak_busy = self.peak_busy.max(self.capacity - free);
            self.sent += 1
        }
        // 출력 버퍼가 잠긴 동안에만 압축 AU를 빌린다. 소비자 오류도 잠금 해제 후 전파한다.
        let (acquired, consumed, result, index, idr) = self
            .encoder
            .receive_packet_with(|packet| {
                let acquired = Instant::now();
                let result = if packet.pts != pts {
                    Err(std::io::Error::other("입출력 PTS 불일치"))
                } else {
                    self.output.push(EncodedFrame {
                        index: packet.frame_index,
                        size: self.size,
                        ready: acquired,
                        data: packet.data,
                        pts: packet.pts,
                        keyframe: packet.keyframe,
                    })
                };
                (
                    acquired,
                    Instant::now(),
                    result,
                    packet.frame_index,
                    packet.keyframe,
                )
            })
            .map_err(|e| format!("NVENC 출력 수신 실패: {e}"))?
            .ok_or("즉시 출력이 없습니다. 지연 프레임이 필요한 설정은 지원하지 않습니다.")?;
        let returned = Instant::now();
        check_slots(self.capacity, self.encoder.free_slots(), 0)?;
        if measured {
            self.locked += 1;
            self.submit.record(sent - submit);
            self.complete.record(acquired - start);
            if detail {
                if let Some(interval) = self.extremes.record(Submission {
                    at: submit,
                    pts,
                    prepare: submit - start,
                    wait: acquired - sent,
                    index,
                }) {
                    self.submit_intervals.record(interval);
                    self.short_intervals +=
                        u64::from(interval.as_nanos() * u128::from(self.fps) * 2 < 1_000_000_000);
                }
                let sample = Sample {
                    point: frame.point,
                    index,
                    idr,
                    prepare: submit - start,
                    submit: sent - submit,
                    wait: acquired - sent,
                };
                if sample.total() > self.peak.total() {
                    self.peak = sample
                }
                if sample.submit > self.slow_submit.submit {
                    self.slow_submit = sample
                }
                self.prepare.record(submit - start);
                self.lock.record(acquired - sent);
                self.consumer.record(consumed - acquired);
                self.unlock.record(returned - consumed);
                self.input.collect();
            }
        } else {
            // 파일은 준비 구간의 최초 IDR부터 연속성을 유지한다.
            self.warm_frames = self.output.frames;
            self.warm_bytes = self.output.bytes;
            self.warm_idrs = self.output.idrs;
        }
        result.map_err(|e| format!("H.264 검증 또는 쓰기 실패: {e}"))?;
        Ok(())
    }

    pub fn finish(
        &mut self,
        elapsed: Duration,
        received: u64,
        lost_notifications: u64,
    ) -> Result<()> {
        // 프로세스당 한 세션이다. EOS 제출 및 종료 작업은 합산하지 않는다.
        #[cfg(feature = "driver-timing")]
        if self.sent > 0 {
            for (stage, count, nanos) in rusty_nvenc::probe::snapshot() {
                if count != 0 {
                    println!(
                        "NVENC 드라이버 CPU {stage} | 호출 {count} | 호출당 평균 {:.6} ms",
                        nanos as f64 / count as f64 / 1e6
                    );
                }
            }
        }
        self.encoder
            .finish()
            .map_err(|e| format!("NVENC 종료 실패: {e}"))?;
        let frames = self.output.frames - self.warm_frames;
        if self.encoder.receive_packet()?.is_some()
            || frames + self.skipped + self.skipped_duplicate != received
            || frames != self.sent
            || self.locked != frames
        {
            return Err("제출 프레임과 출력 프레임 수가 일치하지 않습니다.".into());
        }
        check_slots(self.capacity, self.encoder.free_slots(), 0)?;
        self.encoder.release_textures();
        if self.profile {
            println!(
                "NVENC 슬롯 최대 점유 {} | 동기 경로 상한 1 | 종료 시 가용 {}/{} | 입력 등록 캐시 비움",
                self.peak_busy,
                self.encoder.free_slots(),
                self.capacity
            );
        }
        self.output
            .finish()
            .map_err(|e| format!("출력 파일 마무리 실패: {e}"))?;
        let seconds = elapsed.as_secs_f64();
        let bytes = self.output.bytes - self.warm_bytes;
        println!(
            "입력 {} ({:.2} FPS) | 인코딩 입력 {} ({:.2} FPS) | 완료 {} ({:.2} FPS) | 소비 {} ({:.2} FPS)",
            received,
            received as f64 / seconds,
            self.sent,
            self.sent as f64 / seconds,
            self.locked,
            self.locked as f64 / seconds,
            frames,
            frames as f64 / seconds
        );
        println!(
            "IDR {} | FPS 제한 제외 {} | 중복·역행 제외 {} | 큐 포화 알림 누락 {} | 인코딩 오류 0 | 준비 출력 {}장",
            self.output.idrs - self.warm_idrs,
            self.skipped,
            self.skipped_duplicate,
            lost_notifications,
            self.warm_frames
        );
        println!(
            "압축 데이터 {} 바이트 | 실제 평균 {:.2} kbps",
            bytes,
            bytes as f64 * 8. / seconds / 1000.
        );
        if self.profile {
            self.comparison.report();
            self.submit_intervals.print("실제 제출 시작 간격");
            self.extremes.report();
            println!("목표 반 주기 미만 제출 간격 {}건", self.short_intervals);
            if frames > 0 {
                self.peak.report("최대 전체 처리 표본");
                if self.peak.index != self.slow_submit.index {
                    self.slow_submit.report("최대 제출 표본")
                }
            }
        }
        self.input.profile.report();
        for (label, timing) in [
            ("FPS 판단", &self.decision),
            ("입력 준비", &self.prepare),
            ("제출 API", &self.submit),
            ("완료 대기·Bitstream Lock", &self.lock),
            ("AU 검증·소비", &self.consumer),
            ("Unlock·매핑 반환", &self.unlock),
            ("GPU 입력 준비~출력 수신", &self.complete),
        ] {
            timing.print(label)
        }
        if frames == 0 {
            return Err("측정 구간에 인코딩 출력이 없습니다.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_texture_requires_all_slots_back_before_reuse() {
        for capacity in [1, 2, 8] {
            assert!(check_slots(capacity, capacity, 0).is_ok());
            assert!(check_slots(capacity, capacity - 1, 1).is_ok());
            assert!(check_slots(capacity, capacity - 1, 0).is_err());
            assert!(check_slots(capacity, capacity, 1).is_err());
        }
        assert!(check_slots(0, 0, 0).is_err());
        assert!(check_slots(2, 3, 0).is_err());
        assert!(check_slots(2, 0, 1).is_err());
    }

    #[test]
    fn submission_pairs_keep_selected_pts_and_distinct_wall_clock() {
        let start = Instant::now();
        let mut stats = Extremes::default();
        for (i, ms) in [0, 35, 42, 59].into_iter().enumerate() {
            stats.record(Submission {
                at: start + Duration::from_millis(ms),
                pts: i as u64 * 140_000,
                prepare: Duration::ZERO,
                wait: Duration::ZERO,
                index: i as u32,
            });
        }
        let (a, b) = stats.shortest.unwrap();
        assert_eq!((a.index, b.index, b.pts - a.pts), (1, 2, 140_000));
        let (a, b) = stats.longest.unwrap();
        assert_eq!(
            (a.index, b.index, b.at - a.at),
            (0, 1, Duration::from_millis(35))
        );
    }
}
