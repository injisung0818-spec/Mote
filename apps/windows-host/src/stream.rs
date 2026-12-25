use std::{
    fs::File,
    io::{self, Write},
    path::Path,
    time::Duration,
};

/// WGC 타임스탬프(100 ns)를 목표 FPS의 구간 번호로 변환한다.
#[derive(Default)]
pub struct Pacer {
    origin: Option<u64>,
    last: Option<u64>,
}

impl Pacer {
    pub fn accept(&mut self, pts: u64, fps: u32) -> bool {
        let first = *self.origin.get_or_insert(pts);
        // 60 Hz 한 주기는 100 ns 정수로 표현되지 않으므로 가장 가까운 구간을 택한다.
        let slot =
            (u128::from(pts.saturating_sub(first)) * u128::from(fps) + 5_000_000) / 10_000_000;
        if self.last.is_some_and(|last| slot <= u128::from(last)) {
            return false;
        }
        self.last = Some(slot as u64);
        true
    }
}

/// 압축 데이터의 수명은 소비자가 반환할 때까지다. PTS 단위는 100 ns다.
pub struct EncodedFrame<'a> {
    pub data: &'a [u8],
    pub pts: u64,
    pub keyframe: bool,
}

#[derive(Default)]
pub struct Output {
    file: Option<File>,
    last_pts: Option<u64>,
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

#[derive(Default)]
pub struct Timing(Vec<Duration>);

impl Timing {
    pub fn record(&mut self, elapsed: Duration) {
        self.0.push(elapsed);
    }

    pub fn summary(&mut self) -> Option<[f64; 4]> {
        let n = self.0.len();
        if n == 0 {
            return None;
        }
        self.0.sort_unstable();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let percentile = |p: usize| ms(self.0[(n * p).div_ceil(100) - 1]);
        Some([
            ms(self.0.iter().sum()) / n as f64,
            percentile(50),
            percentile(95),
            percentile(100),
        ])
    }
}
