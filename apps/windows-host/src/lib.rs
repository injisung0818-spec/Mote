//! 로컬 진단 도구와 Windows 인코더가 공유하는 설정 및 비트스트림 처리.
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod gpu;
pub mod notify;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod nvenc;
pub mod options;
pub mod profile;
#[cfg(all(windows, target_arch = "x86_64"))]
mod query;
pub mod stream;
