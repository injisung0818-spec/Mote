//! 인코더 전용 텍스처 한 장을 재사용한다. 변환 시에만 중간 텍스처를 둔다.
use rusty_nvenc::{D3d11Device, D3d11Texture, PixelFormat};
use std::mem::ManuallyDrop;
use windows::{
    Win32::Graphics::{Direct3D11::*, Dxgi::Common::*},
    core::Interface,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Input {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    target: D3d11Texture,
    converter: Option<Converter>,
    size: (u32, u32),
}

impl Input {
    pub fn new(
        native: &ID3D11Device,
        device: &D3d11Device,
        size: (u32, u32),
        output: (u32, u32),
        format: PixelFormat,
        fps: u32,
    ) -> Result<Self> {
        if native.as_raw() != device.as_raw() {
            return Err("WGC와 인코더의 D3D11 장치가 다릅니다.".into());
        }
        let context = unsafe { native.GetImmediateContext()? };
        let target = device
            .create_texture(format, output.0, output.1)
            .map_err(|e| format!("NVENC 입력 버퍼 할당 실패: {e}"))?;
        let converter = if size == output && format == PixelFormat::Bgra8 {
            None
        } else {
            Some(
                Converter::new(native, device, &target, size, fps)
                    .map_err(|e| format!("GPU 크기 조정 또는 색상 변환 초기화 실패: {e}"))?,
            )
        };
        Ok(Self {
            device: native.clone(),
            context,
            target,
            converter,
            size,
        })
    }

    pub fn prepare(&mut self, texture: &ID3D11Texture2D) -> Result<&D3d11Texture> {
        // CopyResource는 오류 코드를 반환하지 않으므로 복사 전에 모양과 장치를 확인한다.
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        if (desc.Width, desc.Height) != self.size
            || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
            || (desc.MipLevels, desc.ArraySize, desc.SampleDesc.Count) != (1, 1, 1)
            || unsafe { texture.GetDevice()? } != self.device
        {
            return Err("입력 크기, 포맷 또는 장치가 변경되었습니다. 다시 시작하세요.".into());
        }
        if let Some(convert) = &mut self.converter {
            unsafe { self.context.CopyResource(&convert.source, texture) };
            convert.blit()?;
        } else {
            let dst = view(&self.target);
            unsafe { self.context.CopyResource(&dst, texture) };
        }
        // 복사 명령을 제출한다. GPU 작업 완료 여부는 NVENC 출력 수신 시점에 판단한다.
        unsafe {
            self.context.Flush();
            self.device.GetDeviceRemovedReason()?;
        }
        Ok(&self.target)
    }
}

fn view(texture: &D3d11Texture) -> ID3D11Texture2D {
    // 라이브러리가 보유한 유효한 ID3D11Texture2D를 빌려 독립된 COM 참조를 만든다.
    unsafe {
        ID3D11Texture2D::from_raw_borrowed(&texture.as_raw())
            .unwrap()
            .clone()
    }
}

struct Converter {
    context: ID3D11VideoContext1,
    processor: ID3D11VideoProcessor,
    source: ID3D11Texture2D,
    input: ID3D11VideoProcessorInputView,
    output: ID3D11VideoProcessorOutputView,
    index: u32,
}

impl Converter {
    fn new(
        native: &ID3D11Device,
        device: &D3d11Device,
        target: &D3d11Texture,
        size: (u32, u32),
        fps: u32,
    ) -> Result<Self> {
        let video: ID3D11VideoDevice = native.cast()?;
        let context: ID3D11VideoContext1 = unsafe { native.GetImmediateContext()? }.cast()?;
        let rate = DXGI_RATIONAL {
            Numerator: fps,
            Denominator: 1,
        };
        let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputWidth: size.0,
            InputHeight: size.1,
            InputFrameRate: rate,
            OutputWidth: target.width(),
            OutputHeight: target.height(),
            OutputFrameRate: rate,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        let rgb = DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709;
        let (format, space) = if target.format() == PixelFormat::Nv12 {
            (
                DXGI_FORMAT_NV12,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            )
        } else {
            (DXGI_FORMAT_B8G8R8A8_UNORM, rgb)
        };
        // WGC 원본의 바인딩 옵션에 의존하지 않도록 고정 입력 뷰를 사용한다.
        let source = view(&device.create_texture(PixelFormat::Bgra8, size.0, size.1)?);
        let mut input = None;
        let mut output = None;
        let processor = unsafe {
            let enumeration = video.CreateVideoProcessorEnumerator(&desc)?;
            if !enumeration
                .cast::<ID3D11VideoProcessorEnumerator1>()?
                .CheckVideoProcessorFormatConversion(
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    rgb,
                    format,
                    space,
                )?
                .as_bool()
            {
                return Err("GPU가 요청한 SDR 포맷 변환을 지원하지 않습니다.".into());
            }
            let processor = video.CreateVideoProcessor(&enumeration, 0)?;
            video.CreateVideoProcessorInputView(
                &source,
                &enumeration,
                &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut input),
            )?;
            video.CreateVideoProcessorOutputView(
                &view(target),
                &enumeration,
                &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut output),
            )?;
            context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            context.VideoProcessorSetStreamColorSpace1(&processor, 0, rgb);
            context.VideoProcessorSetOutputColorSpace1(&processor, space);
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            processor
        };
        Ok(Self {
            context,
            processor,
            source,
            input: input.ok_or("GPU 입력 뷰 생성 실패")?,
            output: output.ok_or("GPU 출력 뷰 생성 실패")?,
            index: 0,
        })
    }

    fn blit(&mut self) -> Result<()> {
        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            InputFrameOrField: self.index,
            pInputSurface: ManuallyDrop::new(Some(self.input.clone())),
            ..Default::default()
        };
        // 스트림 구조체가 직접 해제하지 않는 COM 참조를 성공·실패 모두에서 반환한다.
        let result = unsafe {
            let result = self.context.VideoProcessorBlt(
                &self.processor,
                &self.output,
                self.index,
                std::slice::from_ref(&stream),
            );
            ManuallyDrop::drop(&mut stream.pInputSurface);
            result
        };
        result.map_err(|e| format!("D3D11 영상 변환 실패: {e}"))?;
        self.index += 1;
        Ok(())
    }
}
