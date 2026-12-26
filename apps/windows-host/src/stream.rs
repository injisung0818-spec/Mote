use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};

/// 100 ns 단위 PTS에 FPS를 곱해 분수 주기를 보존한다.
#[derive(Default)]
pub struct Pacer {
    next: u128,
    legacy: Option<Slots>,
}

impl Pacer {
    pub fn legacy() -> Self {
        Self {
            legacy: Some(Slots::default()),
            ..Self::default()
        }
    }

    pub fn accept(&mut self, pts: u64, fps: u32) -> bool {
        if let Some(old) = self.legacy.as_mut() {
            return old.accept(pts, fps);
        }
        const PERIOD: u128 = 10_000_000;
        let time = u128::from(pts) * u128::from(fps);
        // 최대 1/4 주기의 조기 도착만 허용한다. 늦은 뒤에는 과거 슬롯을 몰아서 보내지 않는다.
        if time + PERIOD / 4 < self.next {
            return false;
        }
        self.next = if self.next == 0 || time > self.next + PERIOD / 4 {
            time
        } else {
            self.next
        } + PERIOD;
        true
    }
}

/// #7 비교 경로
#[derive(Default)]
struct Slots {
    origin: Option<u64>,
    last: Option<u64>,
}

impl Slots {
    pub fn accept(&mut self, pts: u64, fps: u32) -> bool {
        let first = *self.origin.get_or_insert(pts);
        // 60 Hz 한 주기는 100 ns 정수로 표현되지 않으므로 경계에서 한 틱의 절삭만 보정한다.
        let slot = (u128::from(pts.saturating_sub(first)) + 1) * u128::from(fps) / 10_000_000;
        if self.last.is_some_and(|last| slot <= u128::from(last)) {
            return false;
        }
        self.last = Some(slot as u64);
        true
    }
}

/// 압축 데이터의 수명은 소비자가 반환할 때까지다. PTS 단위는 100 ns다.
pub struct EncodedFrame<'a> {
    pub index: u32,
    pub size: (u32, u32),
    /// 호스트에서 출력 버퍼를 빌린 단조 시각. 전송용 PTS와 구분한다.
    pub ready: std::time::Instant,
    pub data: &'a [u8],
    pub pts: u64,
    pub keyframe: bool,
}

#[derive(Default)]
pub struct Output {
    file: Option<File>,
    last_pts: Option<u64>,
    size: Option<(u32, u32)>,
    pub bytes: u64,
    pub frames: u64,
    pub idrs: u64,
}

impl Output {
    pub fn open(path: Option<&Path>) -> io::Result<Self> {
        let file = path.map(File::create_new).transpose()?;
        Ok(Self {
            file,
            ..Self::default()
        })
    }

    pub fn push(&mut self, frame: EncodedFrame<'_>) -> io::Result<()> {
        let invalid = io::Error::other;
        if u64::from(frame.index) != self.frames || self.size.is_some_and(|size| size != frame.size)
        {
            return Err(invalid("출력 순서 또는 해상도가 변경되었습니다."));
        }
        if self.last_pts.is_some_and(|pts| frame.pts <= pts) {
            return Err(invalid("출력 타임스탬프가 증가하지 않습니다."));
        }
        let mut zeros = 0;
        let mut header = false;
        let mut found = false;
        let (mut sps, mut pps, mut idr, mut slice) = (false, false, false, false);
        for &byte in frame.data {
            if header {
                if byte & 0x80 != 0 || byte & 31 == 0 {
                    return Err(invalid("H.264 NAL 헤더 오류"));
                }
                match byte & 31 {
                    7 => sps = true,
                    8 => pps = true,
                    5 => {
                        if self.frames == 0 && !(sps && pps) {
                            return Err(invalid("첫 IDR 앞에 SPS/PPS가 없습니다."));
                        }
                        idr = true;
                    }
                    1 => slice = true,
                    _ => {}
                }
                header = false;
            } else if byte == 0 {
                zeros += 1;
            } else {
                if byte == 1 && zeros >= 2 {
                    header = true;
                    found = true;
                } else if !found {
                    return Err(invalid("Annex B 시작 코드가 없습니다."));
                }
                zeros = 0;
            }
        }
        if header || !(slice || idr) || idr != frame.keyframe || (self.frames == 0 && !idr) {
            return Err(invalid("H.264 슬라이스 또는 IDR 정보가 잘못되었습니다."));
        }
        if let Some(file) = &mut self.file {
            file.write_all(frame.data)?;
        }
        self.bytes += frame.data.len() as u64;
        self.frames += 1;
        self.idrs += u64::from(idr);
        self.size = Some(frame.size);
        self.last_pts = Some(frame.pts);
        Ok(())
    }

    pub fn finish(&mut self) -> io::Result<()> {
        if let Some(file) = &mut self.file {
            file.flush()?;
            if file.metadata()?.len() != self.bytes {
                return Err(io::Error::other("파일 크기가 출력 바이트 수와 다릅니다."));
            }
            println!("출력 파일 크기: {} 바이트", self.bytes);
        }
        Ok(())
    }
}

pub use crate::profile::Times as Timing;
