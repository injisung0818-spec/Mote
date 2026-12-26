//! 윈도 서버의 가시성이나 화면 주기에 의존하지 않는 GPU 비교.
use crate::{
    annex::Result,
    decoder::{Buffer, FULL},
    player::{Player, Samples},
};
use crate::{decoder::VIDEO, metal::Metal};
use gpui::{Bounds, ContentMask, DevicePixels, PaintSurface, Point, ScaledPixels, Scene, size};
use gpui_platform_apple::metal_renderer::MetalRenderer;
use objc2_core_video::{CVPixelBufferGetHeight, CVPixelBufferGetWidth};
use objc2_metal::{MTLCommandBuffer, MTLCommandBufferStatus};
use std::{
    thread,
    time::{Duration, Instant},
};

fn scene(buffer: &Buffer) -> (Scene, gpui::Size<DevicePixels>) {
    let (w, h) = (
        CVPixelBufferGetWidth(&buffer.0),
        CVPixelBufferGetHeight(&buffer.0),
    );
    let bounds = Bounds {
        origin: Point::default(),
        size: size(ScaledPixels(w as f32), ScaledPixels(h as f32)),
    };
    let mut scene = Scene::default();
    scene.insert_primitive(PaintSurface {
        order: 0,
        bounds,
        content_mask: ContentMask { bounds },
        image_buffer: buffer.0.clone(),
    });
    scene.finish();
    (scene, size(DevicePixels(w as i32), DevicePixels(h as i32)))
}

pub fn run() -> Result<()> {
    let path = std::env::var_os("MOTE_H264").ok_or("파일 필요")?;
    let fps = std::env::var("MOTE_FPS")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|v| matches!(v, 30 | 60))
        .ok_or("30/60 FPS 필요")?;
    let seconds = std::env::var("MOTE_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|v| (1..=86400).contains(v))
        .ok_or("측정 시간 필요")?;
    let mut gpu = Samples::default();
    let mut wait = Samples::default();
    let mode = std::env::var("MOTE_RENDERER").map_err(|_| "경로 누락")?;
    let mut metal = if mode == "gpui-metal" {
        None
    } else {
        Some(Metal::new(mode == "mtk")?)
    };
    let mut renderer = if metal.is_none() {
        Some(MetalRenderer::new_headless(Default::default()).map_err(|_| "Metal 초기화 실패")?)
    } else {
        None
    };
    let pixel = if std::env::var_os("MOTE_VIDEO_RANGE").is_some() {
        if metal.is_none() {
            return Err("GPUI는 420f만 지원");
        }
        VIDEO
    } else {
        FULL
    };
    let mut player = Player::new(path.into(), fps, pixel, Some(seconds), true);
    let mut heartbeat = Instant::now();
    loop {
        if let Some(m) = metal.as_ref()
            && !m.can_draw()?
        {
            if player.finish_hidden() {
                break;
            }
            thread::sleep(Duration::from_millis(8));
            continue;
        }
        let Some(p) = player.take() else {
            if player.finished() {
                break;
            }
            thread::sleep(Duration::from_micros(500));
            continue;
        };
        let start = Instant::now();
        let (measured, elapsed) = if let Some(renderer) = renderer.as_mut() {
            let (scene, extent) = scene(&p.buffer);
            let cmd = renderer
                .render_scene(&scene, extent)
                .map_err(|_| "GPUI 제출 실패")?;
            let measured = player.submit(&p, start);
            cmd.waitUntilCompleted();
            if cmd.status() != MTLCommandBufferStatus::Completed {
                return Err("GPU 오류");
            }
            (measured, cmd.GPUEndTime() - cmd.GPUStartTime())
        } else {
            let m = metal.as_mut().ok_or("MTK 없음")?;
            m.submit(&p.buffer, false, p.index)?;
            (player.submit(&p, start), m.wait(None)?)
        };
        if measured {
            player.callbacks += 1;
            gpu.add(Duration::try_from_secs_f64(elapsed).map_err(|_| "GPU 시간 오류")?);
            wait.add(p.ready.elapsed());
        }
        if heartbeat.elapsed().as_secs() >= 60 {
            println!("{}", player.status());
            heartbeat = Instant::now();
        }
    }
    println!("gpu={} ready_to_finish={}", gpu.summary(), wait.summary());
    player.report();
    if !player.successful() || player.callbacks == 0 {
        return Err("GPU 완료 프레임 없음");
    }
    Ok(())
}

// 고정된 로컬 합성 테스트 경로만 사용한다. 화면 파일이나 렌더 타깃은 저장하지 않는다.
pub fn colors() -> Result<()> {
    use crate::decoder::Decoder;
    let mut renderer =
        MetalRenderer::new_headless(Default::default()).map_err(|_| "Metal 초기화 실패")?;
    let mut metal = Metal::new(false)?;
    for range in ["tv", "pc"] {
        let units =
            crate::annex::load(std::path::Path::new(&format!("local/vt/1920-{range}.h264")))?;
        let u = units.first().ok_or("AU 없음")?;
        for pixel in [FULL, VIDEO] {
            let mut decoder = Decoder::open(&u.config, pixel)?;
            let buffer = decoder.decode(u, 0, 60)?;
            println!(
                "bars {range} {} {:?}",
                if pixel == FULL { "f" } else { "v" },
                buffer.bars()?
            );
            metal.submit(&buffer, true, -1)?;
            let mut rgb = [[0; 3]; 8];
            metal.wait(Some(&mut rgb))?;
            println!("mtk {rgb:?}");
            if pixel == FULL {
                let (scene, extent) = scene(&buffer);
                let image = renderer
                    .render_scene_to_image(&scene, extent)
                    .map_err(|_| "GPUI 표본 실패")?;
                for (i, c) in rgb.iter_mut().enumerate() {
                    c.copy_from_slice(
                        &image
                            .get_pixel((2 * i as u32 + 1) * image.width() / 16, image.height() / 4)
                            .0[..3],
                    );
                }
                println!("gpui {rgb:?}");
            }
        }
    }
    Ok(())
}

// 개인 파일의 픽셀과 파일명은 출력하지 않고 렌더러별 오차 누계만 남긴다.
pub fn compare(path: &std::path::Path) -> Result<()> {
    use crate::decoder::Decoder;
    let units = crate::annex::load(path)?;
    let mut renderer =
        MetalRenderer::new_headless(Default::default()).map_err(|_| "Metal 초기화 실패")?;
    let mut metal = Metal::new(false)?;
    let mut decoder = None::<Decoder>;
    let mut count = 0;
    let mut sums = [0u64; 2];
    let mut peaks = [0u8; 2];
    for (i, u) in units.iter().enumerate() {
        if decoder.as_ref().is_none_or(|d| d.config != u.config) {
            decoder = Some(Decoder::open(&u.config, FULL)?);
        }
        let buffer = decoder
            .as_mut()
            .ok_or("세션 없음")?
            .decode(u, i as i64, 60)?;
        if i % 60 != 0 {
            continue;
        }
        let (w, h) = u.config.size;
        if w % 32 != 0 || h % 8 != 0 {
            return Err("색차 표본 좌표 정렬 필요");
        }
        let (scene, extent) = scene(&buffer);
        let image = renderer
            .render_scene_to_image(&scene, extent)
            .map_err(|_| "GPUI 표본 실패")?;
        metal.submit(&buffer, true, -1)?;
        let mut rgb = [[0; 3]; 8];
        metal.wait(Some(&mut rgb))?;
        for (n, [y, u, v]) in buffer.interpolated()?.into_iter().enumerate() {
            let (u, v) = (u - 128., v - 128.);
            let expected = [
                y + 1.5748 * v,
                y - 0.187324 * u - 0.468124 * v,
                y + 1.8556 * u,
            ];
            let gpui = image.get_pixel((2 * n as u32 + 1) * w / 16, h / 4);
            for (j, reference) in expected.into_iter().enumerate() {
                for (k, value) in [gpui.0[j], rgb[n][j]].into_iter().enumerate() {
                    let error = value.abs_diff(reference.round().clamp(0., 255.) as u8);
                    sums[k] += u64::from(error);
                    peaks[k] = peaks[k].max(error);
                }
                count += 1;
            }
        }
    }
    println!(
        "channels={count} gpui={:.3}/{} mtk={:.3}/{}",
        sums[0] as f64 / count as f64,
        peaks[0],
        sums[1] as f64 / count as f64,
        peaks[1]
    );
    Ok(())
}
