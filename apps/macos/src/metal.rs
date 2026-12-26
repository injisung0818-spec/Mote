//! 메인 스레드 전용. 제출한 평면과 원본 버퍼는 완료 대기 후 브리지에서 해제한다.
use crate::{annex::Result, decoder::Buffer};
use objc2_core_video::CVPixelBuffer;
use std::{ffi::c_void, ptr::NonNull};

unsafe extern "C" {
    fn mote_metal_new(visible: bool) -> *mut c_void;
    fn mote_submit(handle: *mut c_void, input: &CVPixelBuffer, readback: bool, frame: i64) -> bool;
    fn mote_events(handle: *mut c_void) -> i32;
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
    pub fn can_draw(&self) -> Result<bool> {
        match unsafe { mote_events(self.0.as_ptr()) } {
            1 => Ok(true),
            2 => Ok(false),
            _ => Err("창 닫힘"),
        }
    }
    pub fn submit(&mut self, buffer: &Buffer, readback: bool, frame: i64) -> Result<()> {
        if !unsafe { mote_submit(self.0.as_ptr(), &buffer.0, readback, frame) } {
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

// 실제 창의 제출 루프는 AppKit 메인 스레드에서 실행된다.
pub fn visible() -> bool {
    unsafe extern "C" {
        fn mote_window_visible() -> bool;
    }
    unsafe { mote_window_visible() }
}

// 실제 창을 소유하는 메인 스레드에서만 호출한다.
pub fn watch() {
    unsafe extern "C" {
        fn mote_watch();
    }
    unsafe { mote_watch() }
}

impl Metal {
    pub fn layout(&mut self, window: &gpui::Window, top: f32, bottom: f32) -> Result<bool> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        unsafe extern "C" {
            fn mote_layout(handle: *mut c_void, parent: *mut c_void, top: f64, bottom: f64) -> i32;
        }
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return Err("창 핸들 없음");
        };
        let RawWindowHandle::AppKit(view) = handle.as_raw() else {
            return Err("AppKit 뷰 없음");
        };
        // 부모 포인터는 이 호출 동안만 빌린다. 창을 소유하거나 별도 이벤트 루프를 돌리지 않는다.
        match unsafe {
            mote_layout(
                self.0.as_ptr(),
                view.ns_view.as_ptr(),
                top.into(),
                bottom.into(),
            )
        } {
            1 => Ok(true),
            0 => Ok(false),
            _ => Err("영상 뷰 연결 실패"),
        }
    }
}
