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

pub struct Pipeline {
    peak: Sample,
    slow_submit: Sample,
    // 먼저 인코더를 내려 매핑과 등록을 해제한 다음 입력 텍스처를 해제한다.
    encoder: Encoder,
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
    last_submit: Option<Instant>,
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
            last_submit: None,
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
        if self.encoder.free_slots() == 0 {
            return Err("NVENC 입력 슬롯이 없습니다.".into());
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
        if measured {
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
        if measured {
            self.locked += 1;
            self.submit.record(sent - submit);
            self.complete.record(acquired - start);
            if detail {
                if let Some(last) = self.last_submit.replace(submit) {
                    let interval = submit - last;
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
