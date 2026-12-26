//! 순서대로 들어오는 progressive I/P 슬라이스만 허용한다.
use h264_reader::{
    Context,
    nal::{
        Nal, RefNal,
        pps::PicParameterSet,
        sps::{FrameMbsFlags, SeqParameterSet},
    },
    rbsp::BitRead,
};
use std::{fs::File, io::Read, path::Path, sync::Arc};

pub type Result<T> = std::result::Result<T, &'static str>;
const LIMIT: usize = 128 << 20;
const AU_LIMIT: usize = 8 << 20;
#[derive(PartialEq, Debug)]
pub struct Config {
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
    pub size: (u32, u32),
    pub vui: String,
    pub id: u8,
}
pub struct Unit {
    pub config: Arc<Config>,
    pub bytes: Vec<u8>,
    pub idr: bool,
}

pub fn load(path: &Path) -> Result<Vec<Unit>> {
    if !path.is_file() {
        return Err("일반 파일을 선택하세요");
    }
    let f = File::open(path).map_err(|_| "파일 열기 실패")?;
    if !f
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LIMIT as u64)
    {
        return Err("일반 파일 128 MiB 이하만 지원");
    }
    let mut data = Vec::new();
    f.take(LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "읽기 실패")?;
    // 외부 RBSP 판독기가 손상된 헤더에서 예외를 내더라도 재생 작업을 오류로 끝낸다.
    let start = std::time::Instant::now();
    let result = std::panic::catch_unwind(|| parse(&data)).map_err(|_| "손상된 스트림")?;
    if std::env::var_os("MOTE_TRACE").is_some() {
        println!("PARSE {}", start.elapsed().as_nanos());
    }
    result
}

fn config(sps: &[u8], pps: &[u8]) -> Result<Config> {
    if sps.is_empty() || pps.is_empty() {
        return Err("SPS/PPS 누락");
    }
    let s = SeqParameterSet::from_bits(RefNal::new(sps, &[], true).rbsp_bits())
        .map_err(|_| "SPS 오류")?;
    if !matches!(s.frame_mbs_flags, FrameMbsFlags::Frames)
        || s.pic_width_in_mbs_minus1 >= 256
        || s.pic_height_in_map_units_minus1 >= 144
        || s.max_num_ref_frames > 16
    {
        return Err("영상 규격 초과");
    }
    let size = s.pixel_dimensions().map_err(|_| "크기 오류")?;
    if size.0 == 0 || size.1 == 0 || size.0 % 2 != 0 || size.1 % 2 != 0 {
        return Err("NV12 크기 오류");
    }
    let vui = format!(
        "{:?} {:?}",
        s.vui_parameters
            .as_ref()
            .and_then(|v| v.video_signal_type.as_ref()),
        s.vui_parameters
            .as_ref()
            .and_then(|v| v.timing_info.as_ref())
    );
    let mut ctx = Context::new();
    ctx.put_seq_param_set(s);
    let nal = RefNal::new(pps, &[], true);
    let mut bits = nal.rbsp_bits();
    // 슬라이스 그룹의 크기 필드를 읽거나 할당하기 전에 FMO를 거부한다.
    for _ in 0..2 {
        bits.read_ue("id").map_err(|_| "PPS 잘림")?;
    }
    for _ in 0..2 {
        bits.read_bit("flag").map_err(|_| "PPS 잘림")?;
    }
    if bits.read_ue("groups").map_err(|_| "PPS 잘림")? != 0 {
        return Err("FMO 미지원");
    }
    let p = PicParameterSet::from_bits(&ctx, nal.rbsp_bits()).map_err(|_| "PPS 오류")?;
    Ok(Config {
        sps: sps.to_vec(),
        pps: pps.to_vec(),
        size,
        vui,
        id: p.pic_parameter_set_id.id(),
    })
}

fn append(out: &mut Vec<u8>, nal: &[u8]) -> Result<()> {
    if nal.len() > AU_LIMIT - 4 || out.len() + 4 + nal.len() > AU_LIMIT {
        return Err("AU 8 MiB 초과");
    }
    out.extend_from_slice(&(nal.len() as u32).to_be_bytes());
    out.extend_from_slice(nal);
    Ok(())
}

fn split(data: &[u8]) -> Result<Vec<&[u8]>> {
    if data.len() > LIMIT {
        return Err("입력 초과");
    }
    let mut units = Vec::new();
    let mut zeros = 0;
    let mut start = None;
    for (i, &b) in data.iter().enumerate() {
        if b == 0 {
            zeros += 1;
            continue;
        }
        if b == 1 && zeros >= 2 {
            if let Some(at) = start {
                units.push(&data[at..i - zeros])
            }
            if units.len() >= 100_000 {
                return Err("NAL 개수 초과");
            }
            start = Some(i + 1);
        } else if start.is_none() {
            return Err("Annex B 시작 코드 누락");
        }
        zeros = 0;
    }
    units.push(&data[start.ok_or("빈 스트림")?..data.len() - zeros]);
    if units
        .iter()
        .any(|n| n.len() < 2 || n.len() > AU_LIMIT || n[0] & 128 != 0)
    {
        return Err("잘못된 NAL 크기 또는 헤더");
    }
    Ok(units)
}

pub fn parse(data: &[u8]) -> Result<Vec<Unit>> {
    let (mut sps, mut pps) = (&[][..], &[][..]);
    let mut current: Option<Arc<Config>> = None;
    let mut out: Vec<Unit> = Vec::new();
    let mut prefix = vec![];
    let mut last = None;
    let mut parameters = 0;
    for n in split(data)? {
        let kind = n[0] & 31;
        if !matches!(kind, 1 | 5) {
            last = None
        }
        match kind {
            7 | 8 => {
                if n.len() > 65535 {
                    return Err("파라미터 크기 초과");
                }
                let old = if kind == 7 { &mut sps } else { &mut pps };
                if *old != n {
                    *old = n;
                    current = None
                }
            }
            6 | 9 => append(&mut prefix, n)?,
            10..=12 => {}
            1 | 5 => {
                if current.is_none() && kind != 5 {
                    prefix.clear();
                    continue;
                }
                let nal = RefNal::new(n, &[], true);
                let mut bits = nal.rbsp_bits();
                let first = bits.read_ue("first_mb").map_err(|_| "슬라이스 잘림")?;
                let ty = bits.read_ue("type").map_err(|_| "슬라이스 잘림")?;
                let id = bits.read_ue("pps").map_err(|_| "슬라이스 잘림")?;
                if !matches!(ty, 0 | 2 | 5 | 7) || n.len() < 4 {
                    return Err("I/P 슬라이스만 지원");
                }
                if current.is_none() {
                    parameters += sps.len() + pps.len();
                    if parameters > 8 << 20 {
                        return Err("누적 파라미터 상한 초과");
                    }
                    current = Some(Arc::new(config(sps, pps)?))
                }
                let cfg = current.as_ref().ok_or("파라미터 누락")?;
                if id != u32::from(cfg.id) {
                    return Err("PPS 불일치");
                }
                if first == 0 {
                    if out.len() >= 18000 {
                        return Err("프레임 상한 초과");
                    }
                    out.push(Unit {
                        config: cfg.clone(),
                        bytes: std::mem::take(&mut prefix),
                        idr: kind == 5,
                    });
                } else if last.is_none_or(|v| first <= v) {
                    return Err("슬라이스 순서 오류");
                }
                let au = out.last_mut().ok_or("첫 슬라이스 누락")?;
                if au.idr != (kind == 5) {
                    return Err("IDR 불일치");
                }
                append(&mut au.bytes, n)?;
                last = Some(first);
            }
            _ => return Err("지원하지 않는 NAL"),
        }
    }
    if out.is_empty() {
        return Err("초기 IDR 누락");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_prefixes() {
        let bytes = [0, 0, 1, 9, 240, 0, 0, 0, 1, 6, 128, 0, 0];
        assert_eq!(split(&bytes).unwrap(), [&[9, 240][..], &[6, 128][..]]);
        let mut out = vec![];
        append(&mut out, &bytes[3..5]).unwrap();
        assert_eq!(out, [0, 0, 0, 2, 9, 240]);
    }
    #[test]
    fn corrupt_headers() {
        for data in [
            &[][..],
            &[0, 0, 1],
            &[0, 0, 1, 0, 0, 1, 9, 240],
            &[1, 2, 3],
            &[0, 0, 1, 0x65, 0x80],
            &[0, 0, 1, 0x65, 0xb8, 1, 2],
            &[0, 0, 1, 0x41, 0xe0, 1, 2],
        ] {
            assert!(parse(data).is_err());
        }
        assert!(append(&mut vec![], &vec![1; AU_LIMIT]).is_err());
    }
    #[test]
    fn multi_slice() {
        // 로컬 합성 1080p의 SPS/PPS와 경계 판정용 모의 슬라이스 헤더
        let mut data = vec![
            0, 0, 1, 103, 100, 0, 42, 172, 180, 3, 192, 17, 63, 46, 2, 212, 8, 8, 5, 0, 0, 3, 0, 1,
            0, 0, 3, 0, 120, 15, 24, 50, 160, 0, 0, 1, 104, 239, 2, 188, 176,
        ];
        data.extend_from_slice(&[
            0, 0, 1, 101, 0xb8, 1, 2, 0, 0, 1, 101, 0x4e, 1, 2, 0, 0, 1, 65, 0xe0, 1, 2,
        ]);
        for i in 0..data.len() {
            let _ = parse(&data[..i]);
        }
        for i in 0..data.len() {
            for j in 0..8 {
                let mut tmp = data.clone();
                tmp[i] ^= 1 << j;
                let _ = parse(&tmp);
            }
        }
        let units = parse(&data).unwrap();
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].bytes.len(), 16);
        assert_eq!(units[0].config.size, (1920, 1080));
        let mut extra = vec![0, 0, 1, 65, 0xe0, 1, 2, 0, 0, 1, 9, 240, 0, 0, 1, 6, 128];
        extra.extend(data);
        let with_aud = parse(&extra).unwrap();
        assert_eq!(with_aud.len(), 2);
        assert_eq!(with_aud[0].bytes.len(), 28);
        assert_eq!(&with_aud[0].bytes[..6], &[0, 0, 0, 2, 9, 240]);
    }
}
