use gpui::{RenderImage, Window};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_video::*;
use std::{
    ptr::{self, NonNull},
    slice,
    sync::Arc,
};

pub enum Frame {
    Video(CFRetained<CVPixelBuffer>),
    Image(Arc<RenderImage>),
}

pub struct Source {
    width: usize,
    height: usize,
    pool: Option<CFRetained<CVPixelBufferPool>>,
    pub frame: Option<Frame>,
}

/// 호출자는 성공 시 Create 규칙에 따라 소유한 유효 포인터를 전달한다.
unsafe fn owned<T: objc2_core_foundation::Type>(
    status: i32,
    raw: *mut T,
) -> Result<CFRetained<T>, i32> {
    if status != 0 {
        return Err(status);
    }
    // Create 규칙으로 받은 소유권을 하나만 인수한다.
    Ok(unsafe { CFRetained::from_raw(NonNull::new(raw).ok_or(-1)?) })
}

impl Source {
    pub fn new(width: usize, image: bool) -> Result<Self, i32> {
        if !matches!(width, 1920 | 2560) {
            return Err(-1);
        }
        let height = width * 9 / 16;
        let pool = if image {
            None
        } else {
            let mut raw = ptr::null_mut();
            // 시스템 상수와 CF 객체는 사전 생성 동안 유효하며 사전이 값을 유지한다.
            let attrs = unsafe {
                CFDictionary::<CFString, CFType>::from_slices(
                    &[
                        kCVPixelBufferWidthKey,
                        kCVPixelBufferHeightKey,
                        kCVPixelBufferPixelFormatTypeKey,
                        kCVPixelBufferIOSurfacePropertiesKey,
                        kCVPixelBufferMetalCompatibilityKey,
                    ],
                    &[
                        &CFNumber::new_i32(width as i32),
                        &CFNumber::new_i32(height as i32),
                        &CFNumber::new_i32(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange as i32),
                        &CFDictionary::<CFType, CFType>::empty(),
                        CFBoolean::new(true),
                    ],
                )
            };
            Some(unsafe {
                owned(
                    CVPixelBufferPool::create(
                        None,
                        None,
                        Some(attrs.as_opaque()),
                        NonNull::from(&mut raw),
                    ),
                    raw,
                )?
            })
        };
        Ok(Self {
            width,
            height,
            pool,
            frame: None,
        })
    }

    pub fn clear(&mut self, window: &mut Window) {
        if let Some(Frame::Image(old)) = self.frame.take()
            && let Err(error) = window.drop_image(old)
        {
            eprintln!("이미지 해제 실패 {error}")
        }
    }

    pub fn generate(&mut self, tick: usize, window: &mut Window) -> Result<(), i32> {
        let (w, h) = (self.width, self.height);
        let frame = if let Some(pool) = &self.pool {
            let mut raw = ptr::null_mut();
            let limit = CFDictionary::from_slices(
                &[unsafe { kCVPixelBufferPoolAllocationThresholdKey }],
                &[&*CFNumber::new_i32(4)],
            );
            let buffer = unsafe {
                owned(
                    CVPixelBufferPool::create_pixel_buffer_with_aux_attributes(
                        None,
                        pool,
                        Some(limit.as_opaque()),
                        NonNull::from(&mut raw),
                    ),
                    raw,
                )?
            };
            let flags = CVPixelBufferLockFlags::empty();
            // 풀에서 새로 빌린 420f의 두 평면은 잠금 구간에서만 쓴다.
            unsafe {
                let status = CVPixelBufferLockBaseAddress(&buffer, flags);
                if status != 0 {
                    return Err(status);
                }
                let result = (|| {
                    for plane in 0..2 {
                        let stride = CVPixelBufferGetBytesPerRowOfPlane(&buffer, plane);
                        let rows = CVPixelBufferGetHeightOfPlane(&buffer, plane);
                        let base = CVPixelBufferGetBaseAddressOfPlane(&buffer, plane).cast::<u8>();
                        if base.is_null() || stride < w || rows != h >> plane {
                            return Err(-1);
                        }
                        for y in 0..rows {
                            let row = slice::from_raw_parts_mut(base.add(stride * y), w);
                            if plane == 0 {
                                pattern(row, y, h, tick)
                            } else {
                                for (band, pair) in row.chunks_exact_mut(w / 8).zip([
                                    [154, 111],
                                    [148, 92],
                                    [130, 75],
                                    [102, 78],
                                    [72, 118],
                                    [74, 170],
                                    [106, 188],
                                    [141, 170],
                                ]) {
                                    band.as_chunks_mut::<2>().0.fill(pair);
                                }
                            }
                        }
                    }
                    Ok(())
                })();
                let status = CVPixelBufferUnlockBaseAddress(&buffer, flags);
                if status != 0 {
                    return Err(status);
                }
                result?;
            }
            Frame::Video(buffer)
        } else {
            let mut pixels = image::RgbaImage::new(w as u32, h as u32);
            let mut line = vec![0; w];
            for (y, row) in pixels.chunks_exact_mut(w * 4).enumerate() {
                pattern(&mut line, y, h, tick);
                for (pixel, &v) in row.as_chunks_mut::<4>().0.iter_mut().zip(&line) {
                    *pixel = [v, v, v, 255];
                }
            }
            Frame::Image(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
        };
        self.clear(window);
        self.frame = Some(frame);
        Ok(())
    }
}

// 밝기 눈금, 정현파와 이동하는 주사선으로 시간·공간 왜곡을 확인한다.
fn pattern(row: &mut [u8], y: usize, h: usize, tick: usize) {
    let w = row.len();
    let x = tick * 9 % w;
    let wave = (w as f64 * (0.5 + 0.36 * (y as f64 * 8.0 / h as f64 + tick as f64 * 0.045).sin()))
        as usize;
    let level = (180 - 110 * y / h) as u8;
    row.fill(level);
    row[..wave].fill(level - 36);
    if y % (h / 9) < 2 {
        row.fill(level + 20)
    }
    for i in (0..w).step_by(w / 16) {
        row[i] = 210
    }
    row[wave..wave + 6].fill(255);
    row[x..(x + 5).min(w)].fill(255);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_scan_wraps_at_both_widths() {
        for w in [1920, 2560] {
            let mut row = vec![0; w];
            pattern(&mut row, 1, w * 9 / 16, 0);
            let initial = row.clone();
            pattern(&mut row, 1, w * 9 / 16, w.div_ceil(9));
            assert_ne!(row, initial);
        }
    }

    #[test]
    fn creates_supported_pools_only() {
        for width in [1920, 2560] {
            assert!(Source::new(width, false).is_ok())
        }
        assert!(Source::new(1, false).is_err());
    }
}
