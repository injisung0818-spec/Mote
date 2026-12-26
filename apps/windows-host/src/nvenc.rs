//! NVIDIA 어댑터 탐색과 H.264 인코더 초기화. 캡처 전용 경로에서는 호출하지 않는다.
use crate::options::{Format, Settings};
use rusty_nvenc::{
    BufferFormat, Codec, Config, D3d11Device, Driver, Encoder, PixelFormat, Preset, RateControl,
    Session, Tuning, abi,
};
use std::sync::Arc;
use windows::{
    Win32::Graphics::{
        Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
        Direct3D11::{
            D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
            D3D11CreateDevice, ID3D11Device,
        },
        Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND, IDXGIFactory1,
        },
    },
    core::Interface,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn nvidia_device() -> Result<ID3D11Device> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    for index in 0.. {
        let adapter = match unsafe { factory.EnumAdapters1(index) } {
            Ok(adapter) => adapter,
            Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(e) => return Err(e.into()),
        };
        let desc = unsafe { adapter.GetDesc1()? };
        if desc.VendorId != 0x10de || desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let mut device = None;
        // 어댑터를 명시할 때는 드라이버 종류를 UNKNOWN으로 지정한다.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        }
        .map_err(|e| format!("NVIDIA D3D11 장치 생성 실패: {e}"))?;
        println!(
            "GPU: {}",
            String::from_utf16_lossy(&desc.Description).trim_end_matches('\0')
        );
        return device.ok_or_else(|| "NVIDIA D3D11 장치가 없습니다.".into());
    }
    Err("NVIDIA 하드웨어 어댑터를 찾을 수 없습니다. GPU와 드라이버를 확인하세요.".into())
}

fn driver_error(error: rusty_nvenc::Error) -> String {
    let reason = match error {
        rusty_nvenc::Error::NoDriver { .. } => {
            "NVENC 런타임이 없습니다. NVIDIA 드라이버를 설치하세요."
        }
        rusty_nvenc::Error::DriverTooOld { .. } => {
            "NVENC API 12.1 이상을 지원하는 드라이버가 필요합니다."
        }
        _ => "NVENC 드라이버 초기화 실패",
    };
    format!("{reason} ({error})")
}

fn config(options: &Settings, size: (u32, u32), format: PixelFormat) -> Result<Config> {
    let mut c = Config::h264(size.0, size.1);
    c.max_size = Some(size);
    c.pixel_format = format;
    c.frame_rate = (options.fps, 1);
    c.preset = match options.preset {
        1 => Preset::P1,
        2 => Preset::P2,
        3 => Preset::P3,
        4 => Preset::P4,
        _ => return Err("프리셋은 P1~P4만 지원합니다.".into()),
    };
    c.tuning = if options.ultra {
        Tuning::UltraLowLatency
    } else {
        Tuning::LowLatency
    };
    c.rate_control = RateControl::cbr(options.kbps.checked_mul(1000).ok_or("비트레이트 초과")?);
    c.gop_length = Some(options.gop);
    c.b_frames = Some(0);
    c.zero_reorder_delay = Some(true);
    c.output_delay = Some(0);
    c.validate().map_err(|e| format!("H.264 설정 오류: {e}"))?;
    Ok(c)
}

pub fn open(
    native: &ID3D11Device,
    options: &Settings,
    size: (u32, u32),
) -> Result<(Encoder, D3d11Device)> {
    if !matches!(size, (1920, 1080) | (2560, 1440)) {
        return Err("출력은 1920x1080 또는 2560x1440만 지원합니다. --size를 지정하세요.".into());
    }
    let driver = Driver::load().map_err(driver_error)?;
    println!(
        "NVENC API {} (드라이버 최대 {})",
        driver.api_version(),
        driver.max_supported_version()
    );
    // WGC와 같은 ID3D11Device의 유효한 포인터다. 래퍼가 COM 참조를 하나 더 보유한다.
    let device = unsafe { D3d11Device::from_raw(native.as_raw()) }?;
    if device.vendor()? != 0x10de {
        return Err("캡처 장치가 NVIDIA GPU가 아닙니다.".into());
    }
    let session = Session::open_d3d11(Arc::new(driver), &device)
        .map_err(|e| format!("D3D11 NVENC 세션 생성 실패: {e}"))?;
    if !session.codecs()?.contains(&Codec::H264) {
        return Err("GPU에서 H.264 인코딩을 지원하지 않습니다.".into());
    }
    let caps = session.capabilities(Codec::H264)?;
    let format = [PixelFormat::Bgra8, PixelFormat::Nv12]
        .into_iter()
        .filter(|f| match options.format {
            Format::Auto => true,
            Format::Bgra => *f == PixelFormat::Bgra8,
            Format::Nv12 => *f == PixelFormat::Nv12,
        })
        .find(|f| caps.input_formats.contains(&BufferFormat(f.to_abi())))
        .ok_or("NVENC에서 요청한 입력 포맷을 지원하지 않습니다.")?;
    let c = config(options, size, format)?;
    if !caps.supports_size(size.0, size.1) || !caps.presets.contains(&c.preset) {
        return Err("지원하지 않는 H.264 해상도 또는 프리셋입니다.".into());
    }
    if caps
        .get(abi::NV_ENC_CAPS_SUPPORTED_RATECONTROL_MODES)
        .is_some_and(|modes| modes as u32 & abi::NV_ENC_PARAMS_RC_CBR.0 == 0)
    {
        return Err("이 장치는 H.264 CBR을 지원하지 않습니다.".into());
    }
    let encoder =
        Encoder::with_session(session, &c).map_err(|e| format!("H.264 인코더 초기화 실패: {e}"))?;
    if encoder.b_frames() != 0 || encoder.output_delay() != 0 {
        return Err("저지연 인코딩 설정을 적용할 수 없습니다.".into());
    }
    println!(
        "H.264 {:?} {:?} {:?} | 출력 {}x{} | 목표 {} FPS, CBR {} kbps | GOP {}",
        format,
        c.preset,
        c.tuning,
        size.0,
        size.1,
        options.fps,
        options.kbps,
        encoder.gop_length()
    );
    Ok((encoder, device))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::parse;

    #[test]
    fn missing_runtime_returns_actionable_error() {
        // 존재하지 않는 테스트 전용 이름만 System32에서 조회한다.
        let error = unsafe { Driver::load_from("MoteMissingNvencTest_7f65ec7d.dll") }.unwrap_err();
        assert!(matches!(error, rusty_nvenc::Error::NoDriver { .. }));
        assert!(driver_error(error).contains("드라이버"));
    }

    #[test]
    fn low_delay_h264_configuration() {
        for size in [(1920, 1080), (2560, 1440)] {
            for fps in [30, 60] {
                let settings = parse(
                    format!("--primary 1 --encode --fps {fps}")
                        .split_whitespace()
                        .map(str::to_owned),
                )
                .unwrap()
                .encode
                .unwrap();
                for format in [PixelFormat::Bgra8, PixelFormat::Nv12] {
                    let c = config(&settings, size, format).unwrap();
                    assert_eq!(c.frame_rate, (fps, 1));
                    assert_eq!(c.gop_length, Some(fps * 2));
                    assert_eq!(c.b_frames, Some(0));
                    assert_eq!(c.effective_output_delay(), 0);
                    assert!(matches!(c.rate_control,RateControl::Cbr(b) if b.average==12_000_000));
                }
            }
        }
    }
}
