//! D3D11 명령 스트림의 GPU 시각이다. 별도 NVENC 엔진 시간으로 해석하지 않는다.
use std::time::Duration;
use windows::{Win32::Graphics::Direct3D11::*, core::Interface};

pub(crate) struct Queries {
    range: ID3D11Query,
    stamps: [ID3D11Query; 3],
}
impl Queries {
    pub fn new(device: &ID3D11Device) -> Option<Self> {
        let make = |kind| {
            let mut q = None;
            unsafe {
                device
                    .CreateQuery(
                        &D3D11_QUERY_DESC {
                            Query: kind,
                            MiscFlags: 0,
                        },
                        Some(&mut q),
                    )
                    .ok()?;
            }
            q
        };
        Some(Self {
            range: make(D3D11_QUERY_TIMESTAMP_DISJOINT)?,
            stamps: [
                make(D3D11_QUERY_TIMESTAMP)?,
                make(D3D11_QUERY_TIMESTAMP)?,
                make(D3D11_QUERY_TIMESTAMP)?,
            ],
        })
    }
    pub fn begin(&self, c: &ID3D11DeviceContext) {
        unsafe {
            c.Begin(&self.range);
            c.End(&self.stamps[0])
        }
    }
    pub fn copied(&self, c: &ID3D11DeviceContext) {
        unsafe { c.End(&self.stamps[1]) }
    }
    pub fn end(&self, c: &ID3D11DeviceContext) {
        unsafe {
            c.End(&self.stamps[2]);
            c.End(&self.range)
        }
    }
    pub fn read(&self, c: &ID3D11DeviceContext) -> Option<[Duration; 2]> {
        // windows의 Result<()> 래퍼는 S_FALSE도 성공으로 변환한다. S_OK일 때만 읽는다.
        // 호출자는 쿼리 종류에 정확히 맞는 POD 출력 공간을 제공한다.
        unsafe fn get<T: Default>(c: &ID3D11DeviceContext, q: &ID3D11Query) -> Option<T> {
            let mut value = T::default();
            let status = unsafe {
                (Interface::vtable(c).GetData)(
                    c.as_raw(),
                    q.as_raw(),
                    std::ptr::from_mut(&mut value).cast(),
                    size_of::<T>() as u32,
                    D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
                )
            };
            (status.0 == 0).then_some(value)
        }
        let info: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = unsafe { get(c, &self.range)? };
        if info.Disjoint.as_bool() || info.Frequency == 0 {
            return None;
        }
        let [a, b, d] = self.stamps.each_ref().map(|q| unsafe { get::<u64>(c, q) });
        let (a, b, d) = (a?, b?, d?);
        let seconds =
            |ticks: u64| Duration::try_from_secs_f64(ticks as f64 / info.Frequency as f64).ok();
        Some([seconds(b.checked_sub(a)?)?, seconds(d.checked_sub(b)?)?])
    }
}
