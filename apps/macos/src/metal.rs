//! 메인 스레드 전용. 제출한 평면과 원본 버퍼는 완료 대기 후 브리지에서 해제한다.
use crate::{annex::Result, decoder::Buffer};
use objc2_core_video::CVPixelBuffer;
use std::{ffi::c_void, ptr::NonNull};

unsafe extern "C" {
    fn mote_metal_new(visible: bool) -> *mut c_void;
    fn mote_submit(handle: *mut c_void, input: &CVPixelBuffer, readback: bool) -> bool;
    fn mote_events(handle: *mut c_void) -> bool;
    fn mote_wait(handle: *mut c_void, rgb: *mut u8) -> f64;
    fn mote_metal_free(handle: *mut c_void);
}
pub struct Metal(NonNull<c_void>);
impl Metal {
    pub fn new(visible: bool) -> Result<Self> {
        NonNull::new(unsafe { mote_metal_new(visible) })
            .map(Self)
            .ok_or("MTK 초기화 실패")
    }
    pub fn events(&self) -> bool {
        unsafe { mote_events(self.0.as_ptr()) }
    }
    pub fn submit(&mut self, buffer: &Buffer, readback: bool) -> Result<()> {
        if !unsafe { mote_submit(self.0.as_ptr(), &buffer.0, readback) } {
            return Err("MTK 제출 실패");
        }
        Ok(())
    }
    pub fn wait(&mut self, rgb: Option<&mut [[u8; 3]; 8]>) -> Result<f64> {
        let output = rgb.map_or(std::ptr::null_mut(), |v| v.as_mut_ptr().cast());
        let seconds = unsafe { mote_wait(self.0.as_ptr(), output) };
        if seconds < 0. {
            return Err("MTK GPU 오류");
        }
        Ok(seconds)
    }
}
impl Drop for Metal {
    fn drop(&mut self) {
        unsafe { mote_metal_free(self.0.as_ptr()) }
    }
}
