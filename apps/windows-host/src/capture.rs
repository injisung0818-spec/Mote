//! 주 모니터의 SDR 프레임을 같은 스레드의 소비자에게 빌려준다.
use crate::metrics::{Action, Metrics, classify};
use mote_capture::{
    notify::{CAPACITY, Notifications},
    options::Options,
    profile::{Clock, Point, Times, frame_delta},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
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
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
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
const BUFFERS: i32 = CAPACITY as i32;
static STOP: AtomicBool = AtomicBool::new(false);

pub struct Frame<'a> {
    pub texture: &'a ID3D11Texture2D,
    pub point: Point,
    pub pts: u64,
    pub measured: bool,
    pub width: u32,
    pub height: u32,
    pub format: DXGI_FORMAT,
}

fn qpc() -> Option<i64> {
    let mut value = 0;
    unsafe { QueryPerformanceCounter(&mut value) }
        .ok()
        .map(|_| value)
}

const TRACE_LIMIT: usize = 16_384;

#[derive(Default)]
struct Sample {
    callback: Option<i64>,
    acquired: Option<i64>,
    pts: u64,
    width: i32,
    height: i32,
    texture_ns: Option<u128>,
}

#[derive(Default)]
struct Stats {
    rows: Vec<Sample>,
    callback_qpc: Option<i64>,
    acquired_qpc: Option<i64>,
    negative: u64,
    missing: u64,
    metrics: Metrics,
    clock: Clock,
    current: Point,
    peak_gap: Point,
    frequency: i64,
    ages: Times,
    callback: Times,
    received: Times,
    get: Times,
    timestamp: Times,
    texture: Times,
    acquired: u64,
    empty: u64,
    invalid: u64,
    last: Option<Instant>,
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
    let native = if options.encode.is_some() || options.nvidia {
        #[cfg(target_arch = "x86_64")]
        {
            mote_capture::nvenc::nvidia_device()?
        }
        #[cfg(not(target_arch = "x86_64"))]
        return Err("NVENC 진단은 Windows x64에서만 지원합니다.".into());
    } else {
        device()?
    };
    let dxgi: IDXGIDevice = native.cast()?;
    let desc = unsafe { dxgi.GetAdapter()?.GetDesc()? };
    println!(
        "WGC 어댑터 {} | NVIDIA 명시 선택 {}",
        String::from_utf16_lossy(&desc.Description).trim_end_matches('\0'),
        options.nvidia || options.encode.is_some()
    );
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

// windows-rs의 속성 조회가 IGraphicsCaptureSession5를 런타임에 질의한다.
fn read_interval(session: &GraphicsCaptureSession, phase: &str) -> windows::core::Result<i64> {
    let value = session.MinUpdateInterval().map(|span| span.Duration);
    match &value {
        Ok(ticks) => println!(
            "WGC MinUpdateInterval {phase} 조회 성공 {ticks} × 100ns ({:.4} ms)",
            *ticks as f64 / 10_000.0
        ),
        Err(e) => println!(
            "WGC MinUpdateInterval {phase} 조회 실패 HRESULT {:#010X}",
            e.code().0
        ),
    }
    value
}

fn configure_interval(session: &GraphicsCaptureSession, request: Option<u32>) -> Result<()> {
    let initial = read_interval(session, "초기");
    let Some(ms) = request else {
        println!("WGC MinUpdateInterval 기본값 유지");
        return Ok(());
    };
    println!("WGC MinUpdateInterval 요청 {ms} ms");
    initial.map_err(|_| "속성을 읽을 수 없어 설정을 시도하지 않습니다.")?;
    let ticks = i64::from(ms) * 10_000;
    let result = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: ticks });
    match &result {
        Ok(()) => println!("WGC MinUpdateInterval 설정 API 성공"),
        Err(e) => println!(
            "WGC MinUpdateInterval 설정 실패 HRESULT {:#010X}",
            e.code().0
        ),
    }
    let actual = read_interval(session, "설정 후");
    result?;
    if actual? != ticks {
        return Err("요청과 재조회 값이 달라 실험을 중단합니다.".into());
    }
    Ok(())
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
                    options.profile,
                )
            })
            .transpose()?;
        let mut previous = None;
        let session = self.pool.CreateCaptureSession(item)?;
        // 풀 크기만큼 알림만 보관한다. 텍스처를 큐에 넣거나 콜백에서 풀을 다시 만들지 않는다.
        let ready = Arc::new(Notifications::default());
        let closed = Arc::new(AtomicBool::new(false));
        let mut arrived_token = None;
        let mut closed_token = None;
        let mut registered = false;
        let mut stats = Stats::default();
        if options.profile && unsafe { QueryPerformanceFrequency(&mut stats.frequency) }.is_err() {
            stats.frequency = 0;
        }

        let trace = options.trace;
        if trace {
            stats.rows.reserve_exact(TRACE_LIMIT);
        }
        let result = (|| -> Result<()> {
            let report_interval = options.profile || options.min_update_ms.is_some();
            if report_interval {
                configure_interval(&session, options.min_update_ms)?;
            }
            let wake = ready.clone();
            let begin = Arc::new(std::sync::OnceLock::<Instant>::new());
            let clock = begin.clone();
            arrived_token = Some(self.pool.FrameArrived(&TypedEventHandler::new(
                move |_, _| {
                    let now = Instant::now();
                    if let Some(start) = clock.get()
                        && now.saturating_duration_since(*start) >= limit
                    {
                        return Ok(());
                    }
                    let measured = clock.get().is_some_and(|start| now >= *start);
                    let timestamp = if trace && measured { qpc() } else { None };
                    wake.push(now, measured, timestamp);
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
            if options.warmup.is_zero() {
                let _ = begin.set(Instant::now());
            }
            session
                .StartCapture()
                .map_err(|err| format!("캡처 시작 실패. 권한과 그래픽 장치를 확인하세요. {err}"))?;
            if report_interval {
                let active = read_interval(&session, "시작 후");
                if let Some(ms) = options.min_update_ms
                    && active? != i64::from(ms) * 10_000
                {
                    return Err("시작 후 설정이 달라 실험을 중단합니다.".into());
                }
            }
            let start = *begin.get_or_init(|| Instant::now() + options.warmup);
            println!(
                "준비 {}초 | 측정 {}초 | 상세 계측 {}",
                options.warmup.as_secs(),
                limit.as_secs(),
                options.profile
            );
            let end = start + limit;
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                if STOP.load(Ordering::Relaxed) {
                    break;
                }
                let notification = ready.take(left.min(Duration::from_millis(100)));
                let received = Instant::now();
                if closed.load(Ordering::Relaxed) || primary() != self.monitor {
                    return Err("캡처 대상이 닫히거나 변경되었습니다. 주 모니터를 확인한 뒤 다시 실행하세요.".into());
                }
                match notification {
                    Some((arrival, measured, timestamp)) => {
                        stats.callback_qpc = timestamp;
                        if measured {
                            stats.current.offset = received.saturating_duration_since(start);
                            stats.current.queue = received.saturating_duration_since(arrival);
                            if let Some(previous) = stats.last.replace(arrival) {
                                stats.current.callback_gap =
                                    arrival.saturating_duration_since(previous);
                                stats.callback.record(stats.current.callback_gap)
                            }
                            stats.received.record(stats.current.queue);
                        }
                        self.acquire(
                            &mut size,
                            &mut stats,
                            measured,
                            options.profile,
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
                                if let Some(encoder) = &mut pipeline
                                    && let Err(error) = encoder.process(frame)
                                {
                                    eprintln!("출력 처리 중단 1건 · 추가 제출 중지");
                                    return Err(error);
                                }
                                Ok(())
                            },
                        )?;
                        stats.current.prior_work = received.elapsed();
                    }
                    None => unsafe { self.native.GetDeviceRemovedReason()? },
                }
            }
            let elapsed = Instant::now().saturating_duration_since(start);
            let counts = ready.counts();
            if elapsed.is_zero() {
                return Err("준비 중 종료되어 측정값이 없습니다.".into());
            }
            let seconds = elapsed.as_secs_f64();
            println!(
                "WGC 도착 {} ({:.2} FPS) | 획득 {} ({:.2} FPS) | 고유 PTS {} ({:.2} FPS) | 중복 {} | 역행 {}",
                counts.arrivals,
                counts.arrivals as f64 / seconds,
                stats.acquired,
                stats.acquired as f64 / seconds,
                stats.clock.unique,
                stats.clock.unique as f64 / seconds,
                stats.clock.duplicates,
                stats.clock.backwards
            );
            println!(
                "알림 큐 최대 {}/{} | 포화 및 알림 누락 {} | 빈 풀 {} | 크기 제외 {} | 앱 교체 0 | WGC 내부 손실 미측정",
                counts.peak, CAPACITY, counts.full, stats.empty, stats.invalid
            );
            for (label, times) in [
                ("수신된 콜백 간격", &stats.callback),
                ("콜백→알림 수신", &stats.received),
                ("WGC PTS 간격", &stats.clock.intervals),
                ("TryGetNextFrame", &stats.get),
                ("시각 조회", &stats.timestamp),
                ("텍스처 획득·검증", &stats.texture),
            ] {
                times.print(label)
            }
            if options.profile {
                println!(
                    "QPC 주파수 {} Hz | 획득−PTS 음수 {} | 시각 변환 실패 {}",
                    stats.frequency, stats.negative, stats.missing
                );
                stats.ages.print("QPC 합성→프레임 획득 (비음수)");
                if !stats.peak_gap.pts_gap.is_zero() {
                    stats.peak_gap.print("최대 PTS 간격 표본")
                }
            }
            let metrics = &stats.metrics;
            let summary = metrics
                .report(elapsed)
                .ok_or("측정 구간에 수신한 프레임이 없습니다. 화면 갱신과 권한을 확인하세요.")?;
            println!("{summary}");
            #[cfg(target_arch = "x86_64")]
            if let Some(encoder) = &mut pipeline {
                encoder.finish(elapsed, metrics.frames, counts.full)?;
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
        // 캡처 종료 후에만 출력한다. 알림과 프레임의 연결은 FIFO 순서에 의한 추정이다.
        if trace {
            println!(
                "WGC 추적 {}건 | 상한 초과 {}건",
                stats.rows.len(),
                stats.acquired.saturating_sub(stats.rows.len() as u64)
            );
            println!("WGC_TRACE,index,callbackQpc,acquiredQpc,pts100ns,width,height,textureNs");
            for (i, row) in stats.rows.iter().enumerate() {
                println!(
                    "WGC_TRACE,{i},{},{},{},{},{},{}",
                    row.callback.unwrap_or(-1),
                    row.acquired.unwrap_or(-1),
                    row.pts,
                    row.width,
                    row.height,
                    row.texture_ns.map_or(-1, |n| n as i128)
                );
            }
        }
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
        stats: &mut Stats,
        measured: bool,
        profile: bool,
        fixed: bool,
        consume: &mut impl FnMut(Frame<'_>) -> Result<()>,
    ) -> Result<()> {
        let start = Instant::now();
        let frame = match self.pool.TryGetNextFrame() {
            Ok(frame) => frame,
            // 풀 재생성 후 남은 알림에서 WinRT가 성공과 null을 함께 반환할 수 있다.
            Err(e) if e.code().0 == 0 => {
                if measured {
                    stats.empty += 1
                }
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        if measured {
            stats.acquired += 1;
            if profile {
                let elapsed = start.elapsed();
                stats.acquired_qpc = qpc();
                stats.get.record(elapsed)
            }
        }
        let action = inspect(&frame, *size, start, stats, measured, profile, consume);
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
    stats: &mut Stats,
    measured: bool,
    profile: bool,
    consume: &mut impl FnMut(Frame<'_>) -> Result<()>,
) -> Result<Option<SizeInt32>> {
    let stamp = Instant::now();
    let pts =
        u64::try_from(frame.SystemRelativeTime()?.Duration).map_err(|_| "음수 WGC 타임스탬프")?;
    if measured {
        if profile {
            stats.timestamp.record(stamp.elapsed())
        }
        stats.current.pts_gap = stats.clock.observe(pts).unwrap_or_default();
        if profile {
            stats.current.age = match stats
                .acquired_qpc
                .and_then(|counter| frame_delta(counter, stats.frequency, pts))
            {
                Some(delta) if delta < 0 => {
                    stats.negative += 1;
                    None
                }
                Some(delta) => u64::try_from(delta * 100).ok().map(Duration::from_nanos),
                None => {
                    stats.missing += 1;
                    None
                }
            };
            if let Some(age) = stats.current.age {
                stats.ages.record(age)
            }
            if stats.current.pts_gap > stats.peak_gap.pts_gap {
                stats.peak_gap = stats.current
            }
        }
    }
    let content = frame.ContentSize()?;
    let sample = if measured && stats.rows.capacity() > 0 && stats.rows.len() < TRACE_LIMIT {
        stats.rows.push(Sample {
            callback: stats.callback_qpc,
            acquired: stats.acquired_qpc,
            pts,
            width: content.Width,
            height: content.Height,
            texture_ns: None,
        });
        stats.rows.last_mut()
    } else {
        None
    };
    if measured && content != size {
        stats.invalid += 1
    }
    match classify((size.Width, size.Height), (content.Width, content.Height)) {
        Action::Skip => return Ok(None),
        Action::Resize => return Ok(Some(content)),
        Action::Deliver => {}
    }
    let texture_start = Instant::now();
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
    if measured {
        stats.metrics.record(start.elapsed());
        if profile {
            let elapsed = texture_start.elapsed();
            stats.texture.record(elapsed);
            if let Some(row) = sample {
                row.texture_ns = Some(elapsed.as_nanos());
            }
        }
    }
    consume(Frame {
        point: stats.current,
        pts,
        measured,
        texture: &texture,
        width: desc.Width,
        height: desc.Height,
        format: desc.Format,
    })?;
    Ok(None)
}
