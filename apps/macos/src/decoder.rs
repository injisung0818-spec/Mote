//! C 브리지는 입력을 호출 중 복사하고 대기 후 소유 참조 한 개를 반환한다.
use crate::annex::{Config, Result, Unit};
use objc2_core_foundation::CFRetained;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType,
    CVPixelBufferGetPlaneCount, CVPixelBufferGetWidth,
};
use std::{
    ffi::c_void,
    ptr::{self, NonNull},
    sync::Arc,
};

unsafe extern "C" {
    fn mote_open(sps: *const u8, sn: usize, pps: *const u8, pn: usize, pixel: u32) -> *mut c_void;
    fn mote_close(d: *mut c_void);
    fn mote_decode(
        d: *mut c_void,
        bytes: *const u8,
        length: usize,
        index: i64,
        fps: i32,
        out: *mut *mut CVPixelBuffer,
    ) -> i32;
}
pub const FULL: u32 = u32::from_be_bytes(*b"420f");
pub const VIDEO: u32 = u32::from_be_bytes(*b"420v");

pub struct Buffer(pub CFRetained<CVPixelBuffer>);
// 디코딩과 비동기 대기가 끝난 불변 버퍼만 작업 스레드에서 UI로 이동한다.
unsafe impl Send for Buffer {}
pub struct Decoder {
    handle: NonNull<c_void>,
    pub config: Arc<Config>,
    pixel: u32,
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { mote_close(self.handle.as_ptr()) }
    }
}
impl Decoder {
    pub fn open(c: &Arc<Config>, pixel: u32) -> Result<Self> {
        let raw = unsafe {
            mote_open(
                c.sps.as_ptr(),
                c.sps.len(),
                c.pps.as_ptr(),
                c.pps.len(),
                pixel,
            )
        };
        Ok(Self {
            handle: NonNull::new(raw).ok_or("하드웨어 세션 생성 실패")?,
            config: c.clone(),
            pixel,
        })
    }
    pub fn decode(&mut self, u: &Unit, index: i64, fps: i32) -> Result<Buffer> {
        let mut ptr = ptr::null_mut();
        let err = unsafe {
            mote_decode(
                self.handle.as_ptr(),
                u.bytes.as_ptr(),
                u.bytes.len(),
                index,
                fps,
                &mut ptr,
            )
        };
        if err != 0 {
            eprintln!("VideoToolbox 오류 {err}");
            return Err(if err == -2 {
                "하드웨어 미확인"
            } else {
                "디코딩 실패"
            });
        }
        let buffer = unsafe { CFRetained::from_raw(NonNull::new(ptr).ok_or("출력 없음")?) };
        if (
            CVPixelBufferGetWidth(&buffer) as u32,
            CVPixelBufferGetHeight(&buffer) as u32,
        ) != self.config.size
        {
            return Err("SPS와 출력 크기 불일치");
        }
        if CVPixelBufferGetPixelFormatType(&buffer) != self.pixel
            || CVPixelBufferGetPlaneCount(&buffer) != 2
        {
            return Err("출력 포맷 또는 IOSurface 불일치");
        }
        Ok(Buffer(buffer))
    }
}

pub fn throughput(path: &std::path::Path, pixel: u32) -> Result<()> {
    let units = crate::annex::load(path)?;
    let mut decoder = None::<Decoder>;
    let start = std::time::Instant::now();
    for (i, u) in units.iter().enumerate() {
        if decoder.as_ref().is_none_or(|d| d.config != u.config) {
            println!("SPS {:?} {}", u.config.size, u.config.vui);
            decoder = Some(Decoder::open(&u.config, pixel)?)
        }
        decoder
            .as_mut()
            .ok_or("세션 없음")?
            .decode(u, i as i64, 60)?;
    }
    println!(
        "AU={} fps={:.2}",
        units.len(),
        units.len() as f64 / start.elapsed().as_secs_f64()
    );
    Ok(())
}

// 색 검사용. 일반 재생 경로에서는 CPU로 평면을 읽지 않는다.
impl Buffer {
    pub fn bars(&self) -> Result<[[u8; 3]; 8]> {
        Ok(self.samples(false)?.map(|p| p.map(|v| v as u8)))
    }
    pub fn interpolated(&self) -> Result<[[f64; 3]; 8]> {
        self.samples(true)
    }
    fn samples(&self, linear: bool) -> Result<[[f64; 3]; 8]> {
        use objc2_core_video::*;
        let v = &self.0;
        let mut output = [[0.; 3]; 8];
        let flags = CVPixelBufferLockFlags::ReadOnly;
        // 잠금이 유지된 동안에만 두 평면에서 유효한 행·열을 읽는다.
        unsafe {
            if CVPixelBufferLockBaseAddress(v, flags) != 0 {
                return Err("색 표본 잠금 실패");
            }
            let result = (|| {
                for plane in 0..2 {
                    let base = CVPixelBufferGetBaseAddressOfPlane(v, plane).cast::<u8>();
                    let stride = CVPixelBufferGetBytesPerRowOfPlane(v, plane);
                    let w = CVPixelBufferGetWidthOfPlane(v, plane);
                    let h = CVPixelBufferGetHeightOfPlane(v, plane);
                    if base.is_null() || w == 0 || h == 0 || stride < w * (plane + 1) {
                        return Err("잘못된 평면");
                    }
                    for (i, color) in output.iter_mut().enumerate() {
                        let offset = stride * (h / 4) + ((i * 2 + 1) * w / 16) * (plane + 1);
                        for channel in 0..=plane {
                            let addr = offset + channel;
                            let read = |index| f64::from(*base.add(index));
                            // 짝수 좌표의 색차 샘플 중심은 현재 텍셀에서 왼쪽 및 위로 각각 1/4만큼 떨어진다.
                            color[plane + channel] = if linear && plane == 1 && w >= 16 && h >= 4 {
                                (9. * read(addr)
                                    + 3. * read(addr - 2)
                                    + 3. * read(addr - stride)
                                    + read(addr - stride - 2))
                                    / 16.
                            } else {
                                read(addr)
                            };
                        }
                    }
                }
                Ok(output)
            })();
            if CVPixelBufferUnlockBaseAddress(v, flags) != 0 {
                return Err("색 표본 잠금 해제 실패");
            }
            result
        }
    }
}
