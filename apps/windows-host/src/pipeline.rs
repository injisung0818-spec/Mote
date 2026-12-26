use crate::capture::Frame;
use mote_capture::{
    gpu::Input,
    nvenc,
    options::Settings,
    stream::{EncodedFrame, Output, Pacer, Timing},
};
use rusty_nvenc::{Encoder, TextureFrame};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Pipeline {
    // 먼저 인코더를 내려 매핑과 등록을 해제한 다음 입력 텍스처를 해제한다.
    encoder: Encoder,
    input: Input,
    output: Output,
    pacer: Pacer,
    fps: u32,
    skipped: u64,
    submit: Timing,
    complete: Timing,
}

impl Pipeline {
    pub fn new(device: &ID3D11Device, size: (u32, u32), settings: &Settings) -> Result<Self> {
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
        )?;
        let output = Output::open(settings.output.as_deref())
            .map_err(|e| format!("출력 파일 생성 실패 (기존 파일은 덮어쓰지 않습니다): {e}"))?;
        Ok(Self {
            encoder,
            input,
            output,
            pacer: if settings.legacy {
                Pacer::legacy()
            } else {
                Pacer::default()
            },
            fps: settings.fps,
            skipped: 0,
            submit: Timing::default(),
            complete: Timing::default(),
        })
    }

    pub fn process(&mut self, frame: Frame<'_>) -> Result<()> {
        let pts = u64::try_from(frame.timestamp()?).map_err(|_| "음수 WGC 타임스탬프")?;
        if !self.pacer.accept(pts, self.fps) {
            self.skipped += 1;
            return Ok(());
        }
        if self.encoder.free_slots() == 0 {
            return Err("NVENC 입력 슬롯이 없습니다.".into());
        }
        let start = Instant::now();
        let texture = self.input.prepare(frame.texture)?;
        let mut input = TextureFrame::new(texture, pts);
        input.force_keyframe = self.output.frames == 0;
        let submit = Instant::now();
        self.encoder
            .send_texture(&input)
            .map_err(|e| format!("NVENC 제출 실패: {e}"))?;
        self.submit.record(submit.elapsed());
        // 출력 잠금에 성공해야 GPU 사용이 끝난다. 그 전에는 같은 입력을 덮어쓰지 않는다.
        self.encoder
            .receive_packet_with(|packet| {
                self.complete.record(start.elapsed());
                self.output.push(EncodedFrame {
                    data: packet.data,
                    pts: packet.pts,
                    keyframe: packet.keyframe,
                })
            })
            .map_err(|e| format!("NVENC 출력 수신 실패: {e}"))?
            .ok_or("즉시 출력이 없습니다. 지연 프레임이 필요한 설정은 지원하지 않습니다.")?
            .map_err(|e| format!("H.264 검증 또는 쓰기 실패: {e}"))?;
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
        if self.encoder.receive_packet()?.is_some() || self.output.frames + self.skipped != received
        {
            return Err("제출 프레임과 출력 프레임 수가 일치하지 않습니다.".into());
        }
        self.output
            .finish()
            .map_err(|e| format!("출력 파일 마무리 실패: {e}"))?;
        let seconds = elapsed.as_secs_f64();
        println!(
            "입력 {} ({:.2} FPS) | 인코딩 {} ({:.2} FPS) | IDR {} | FPS 제한 제외 {} | 큐 포화 알림 누락 {}",
            received,
            received as f64 / seconds,
            self.output.frames,
            self.output.frames as f64 / seconds,
            self.output.idrs,
            self.skipped,
            lost_notifications
        );
        println!(
            "압축 데이터 {} 바이트 | 실제 평균 {:.2} kbps",
            self.output.bytes,
            self.output.bytes as f64 * 8.0 / seconds / 1000.0
        );
        for (label, timing) in [
            ("제출 API", &mut self.submit),
            ("GPU 입력 준비~출력 수신", &mut self.complete),
        ] {
            let [mean, p50, p95, max] = timing.summary().ok_or("인코딩 표본 없음")?;
            println!("{label} (ms) | 평균 {mean:.3} | p50 {p50:.3} | p95 {p95:.3} | 최대 {max:.3}");
        }
        Ok(())
    }
}
