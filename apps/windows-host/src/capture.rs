//! 주 모니터의 SDR 프레임을 같은 스레드의 소비자에게 빌려준다.
use crate::metrics::{Action, Metrics, classify};
use mote_capture::options::Options;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{RecvTimeoutError, sync_channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HMODULE, POINT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11CreateDevice, ID3D11Device, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM},
                IDXGIDevice,
            },
            Gdi::{HMONITOR, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
        },
        System::{
            Console::{CTRL_C_EVENT, SetConsoleCtrlHandler},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
                RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
            },
        },
    },
    core::{BOOL, Interface, factory},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const BUFFERS: i32 = 2;
static STOP: AtomicBool = AtomicBool::new(false);

pub struct Frame<'a> {
    pub texture: &'a ID3D11Texture2D,
    raw: &'a Direct3D11CaptureFrame,
    pub width: u32,
    pub height: u32,
    pub format: DXGI_FORMAT,
}

impl Frame<'_> {
    pub fn timestamp(&self) -> Result<i64> {
        Ok(self.raw.SystemRelativeTime()?.Duration)
    }
}

unsafe extern "system" fn interrupt(event: u32) -> BOOL {
    if event == CTRL_C_EVENT {
        STOP.store(true, Ordering::Relaxed);
        return true.into();
    }
    false.into()
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // 초기화에 성공한 스레드에서 모든 캡처 객체를 먼저 해제한다.
        unsafe { RoUninitialize() }
    }
}

fn primary() -> HMONITOR {
    // 가상 화면의 원점은 주 모니터에 속한다.
    unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
}

fn device() -> Result<ID3D11Device> {
    let mut native = None;
    // 기본 하드웨어 어댑터를 사용하고 유효한 출력 슬롯 하나만 전달한다.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut native),
            None,
            None,
        )?;
    }
    native.ok_or_else(|| "D3D11 장치를 만들 수 없습니다.".into())
}

fn project(native: &ID3D11Device) -> Result<IDirect3DDevice> {
    let dxgi: IDXGIDevice = native.cast()?;
    let projected = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
    Ok(projected)
}

pub fn run(options: Options) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _apartment = Apartment;
    if !GraphicsCaptureSession::IsSupported()? {
        return Err("Windows Graphics Capture 지원 여부와 캡처 정책을 확인하세요.".into());
    }
    let monitor = primary();
    if monitor.is_invalid() {
        return Err("주 모니터를 찾을 수 없습니다.".into());
    }
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
    let native = if options.encode.is_some() {
        #[cfg(target_arch = "x86_64")]
        {
            mote_capture::nvenc::nvidia_device()?
        }
        #[cfg(not(target_arch = "x86_64"))]
        return Err("NVENC 진단은 Windows x64에서만 지원합니다.".into());
    } else {
        device()?
    };
    let device = project(&native)?;
    let size = item.Size()?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err("주 모니터 크기가 유효하지 않습니다.".into());
    }
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, FORMAT, BUFFERS, size)?;
    let source = Source {
        monitor,
        native,
        device,
        pool,
    };
    // 시작 중 실패하더라도 이미 생성된 풀과 세션의 종료를 시도한다.
    let result = source.session(&item, size, options);
    let close = source.pool.Close();
    result?;
    Ok(close?)
}

struct Source {
    monitor: HMONITOR,
    native: ID3D11Device,
    device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
}

impl Source {
    fn session(
        &self,
        item: &GraphicsCaptureItem,
        mut size: SizeInt32,
        options: Options,
    ) -> Result<()> {
        let limit = options.limit;
        #[cfg(target_arch = "x86_64")]
        let mut pipeline = options
            .encode
            .as_ref()
            .map(|settings| {
                crate::pipeline::Pipeline::new(
                    &self.native,
                    (size.Width as u32, size.Height as u32),
                    settings,
                )
            })
            .transpose()?;
        let mut previous = None;
        let session = self.pool.CreateCaptureSession(item)?;
        // 풀 크기만큼 알림만 보관한다. 텍스처를 큐에 넣거나 콜백에서 풀을 다시 만들지 않는다.
        let (wake, ready) = sync_channel(BUFFERS as usize);
        let closed = Arc::new(AtomicBool::new(false));
        let mut arrived_token = None;
        let mut closed_token = None;
        let mut registered = false;
        let mut metrics = Metrics::default();
        let lost = Arc::new(AtomicU64::new(0));
        let result = (|| -> Result<()> {
            let overflow = lost.clone();
            arrived_token = Some(self.pool.FrameArrived(&TypedEventHandler::new(
                move |_, _| {
                    if wake.try_send(()).is_err() {
                        overflow.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(())
                },
            ))?);
            let flag = closed.clone();
            closed_token = Some(item.Closed(&TypedEventHandler::new(move |_, _| {
                flag.store(true, Ordering::Relaxed);
                Ok(())
            }))?);
            STOP.store(false, Ordering::Relaxed);
            unsafe { SetConsoleCtrlHandler(Some(interrupt), true)? };
            registered = true;
            session
                .StartCapture()
                .map_err(|err| format!("캡처 시작 실패. 권한과 그래픽 장치를 확인하세요. {err}"))?;
            let start = Instant::now();
            while let Some(left) = limit.checked_sub(start.elapsed()) {
                if STOP.load(Ordering::Relaxed) {
                    break;
                }
                let notification = ready.recv_timeout(left.min(Duration::from_millis(100)));
                if closed.load(Ordering::Relaxed) || primary() != self.monitor {
                    return Err("캡처 대상이 닫히거나 변경되었습니다. 주 모니터를 확인한 뒤 다시 실행하세요.".into());
                }
                match notification {
                    Ok(()) => self.acquire(
                        &mut size,
                        &mut metrics,
                        options.encode.is_some(),
                        &mut |frame| {
                            let info = (frame.width, frame.height, frame.format);
                            if previous != Some(info) {
                                println!(
                                    "{}x{} BGRA8_UNORM (DXGI {})",
                                    frame.width, frame.height, frame.format.0
                                );
                                previous = Some(info);
                            }
                            #[cfg(target_arch = "x86_64")]
                            if let Some(encoder) = &mut pipeline {
                                encoder.process(frame)?;
                            }
                            Ok(())
                        },
                    )?,
                    Err(RecvTimeoutError::Timeout) => unsafe {
                        self.native.GetDeviceRemovedReason()?
                    },
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err("프레임 알림이 중단되었습니다.".into());
                    }
                }
            }
            let elapsed = start.elapsed();
            let summary = metrics
                .report(elapsed)
                .ok_or("수신한 프레임이 없습니다. 화면 상태와 캡처 권한을 확인하세요.")?;
            println!("{summary}");
            #[cfg(target_arch = "x86_64")]
            if let Some(encoder) = &mut pipeline {
                encoder.finish(elapsed, metrics.frames, lost.load(Ordering::Relaxed))?;
            }
            Ok(())
        })();
        // 한 단계에서 오류가 발생해도 나머지 정리 작업을 실행한다.
        let arrived = arrived_token
            .map(|t| self.pool.RemoveFrameArrived(t))
            .transpose();
        let closed = closed_token.map(|t| item.RemoveClosed(t)).transpose();
        let stop = session.Close();
        let unregister = registered
            .then(|| unsafe { SetConsoleCtrlHandler(Some(interrupt), false) })
            .transpose();
        result?;
        arrived?;
        closed?;
        stop?;
        unregister?;
        Ok(())
    }

    fn acquire(
        &self,
        size: &mut SizeInt32,
        metrics: &mut Metrics,
        fixed: bool,
        consume: &mut impl FnMut(Frame<'_>) -> Result<()>,
    ) -> Result<()> {
        let start = Instant::now();
        let frame = match self.pool.TryGetNextFrame() {
            Ok(frame) => frame,
            // 풀 재생성 후 남은 알림에서 WinRT가 성공과 null을 함께 반환할 수 있다.
            Err(e) if e.code().0 == 0 => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let action = inspect(&frame, *size, start, metrics, consume);
        let close = frame.Close();
        drop(frame);
        let resize = action?;
        close?;
        if let Some(next) = resize {
            if fixed {
                return Err(
                    "인코딩 중 해상도가 변경되었습니다. 파일을 바꿔 다시 시작하세요.".into(),
                );
            }
            self.pool.Recreate(&self.device, FORMAT, BUFFERS, next)?;
            *size = next;
        }
        Ok(())
    }
}

fn inspect(
    frame: &Direct3D11CaptureFrame,
    size: SizeInt32,
    start: Instant,
    metrics: &mut Metrics,
    consume: &mut impl FnMut(Frame<'_>) -> Result<()>,
) -> Result<Option<SizeInt32>> {
    let content = frame.ContentSize()?;
    match classify((size.Width, size.Height), (content.Width, content.Height)) {
        Action::Skip => return Ok(None),
        Action::Resize => return Ok(Some(content)),
        Action::Deliver => {}
    }
    let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
    // 프레임을 닫기 전에 같은 표면의 D3D11 텍스처와 설명을 조회한다.
    let texture: ID3D11Texture2D = unsafe { surface.GetInterface()? };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut desc) };
    if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
        || (desc.Width, desc.Height) != (content.Width as u32, content.Height as u32)
    {
        return Err(format!(
            "예상하지 못한 텍스처: {}x{}, DXGI {}",
            desc.Width, desc.Height, desc.Format.0
        )
        .into());
    }
    metrics.record(start.elapsed());
    consume(Frame {
        raw: frame,
        texture: &texture,
        width: desc.Width,
        height: desc.Height,
        format: desc.Format,
    })?;
    Ok(None)
}
