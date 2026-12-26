//! 한 작업자가 디코더를 소유하고 UI와 최신 출력 한 장만 공유한다.
use crate::{
    annex,
    decoder::{Buffer, Decoder},
    diagnostics::epoch,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub struct Picture {
    pub index: i64,
    pub buffer: Buffer,
    start: Instant,
    pub ready: Instant,
}
#[derive(Default)]
pub struct Samples {
    count: usize,
    sum: f64,
    values: Vec<f64>,
}
impl Samples {
    pub fn add(&mut self, d: Duration) {
        let ms = d.as_secs_f64() * 1000.;
        self.count += 1;
        self.sum += ms;
        if self.values.len() < 150000 {
            self.values.push(ms)
        }
    }
    fn avg(&self) -> f64 {
        self.sum / self.count.max(1) as f64
    }
    pub fn summary(&mut self) -> String {
        self.values.sort_unstable_by(f64::total_cmp);
        let p = |n: usize| {
            self.values
                .get((self.values.len() * n).div_ceil(100).saturating_sub(1))
                .copied()
                .unwrap_or(f64::NAN)
        };
        format!("{:.4}/{:.4}/{:.4}/{:.4}", self.avg(), p(50), p(95), p(100))
    }
}
#[derive(Default)]
struct State {
    latest: Option<Picture>,
    clock: Option<Instant>,
    error: Option<&'static str>,
    eof: bool,
    end: Option<Instant>,
    size: Option<(u32, u32)>,
    requests: usize,
    errors: usize,
    skips: usize,
    decoded: Samples,
    queue_peak: usize,
    sessions: usize,
}
pub struct Player {
    pub wake: Option<async_channel::Receiver<()>>,
    shared: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    pub repeat: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    prep: Samples,
    total: Samples,
    trace: bool,
    visibility: Option<Instant>,
    pub callbacks: usize,
    pub path: PathBuf,
    pub fps: i32,
    pub pixel: u32,
    pub seconds: Option<u64>,
}
impl Player {
    pub fn new(path: PathBuf, fps: i32, pixel: u32, seconds: Option<u64>, repeat: bool) -> Self {
        let trace = std::env::var_os("MOTE_TRACE").is_some();
        let (notify, wake) = async_channel::bounded(1);
        let mut p = Self {
            wake: Some(wake),
            trace,
            visibility: None,
            shared: Default::default(),
            stop: Default::default(),
            repeat: Arc::new(AtomicBool::new(repeat)),
            worker: None,
            prep: Samples::default(),
            total: Samples::default(),
            callbacks: 0,
            path,
            fps,
            pixel,
            seconds,
        };
        let (shared, stop, repeat, path) = (
            p.shared.clone(),
            p.stop.clone(),
            p.repeat.clone(),
            p.path.clone(),
        );
        p.worker = Some(thread::spawn(move || {
            let run = || -> annex::Result<()> {
                let units = annex::load(&path)?;
                println!(
                    "입력 AU={} SPS {:?} {}",
                    units.len(),
                    units[0].config.size,
                    units[0].config.vui
                );
                let mut decoder = None::<Decoder>;
                let mut sync = false;
                let mut tick = 0i64;
                let origin = Instant::now();
                let warm = if seconds.is_some() { 5 } else { 0 };
                let begin = origin + Duration::from_secs(warm);
                let end = seconds.map(|v| begin + Duration::from_secs(v));
                shared.lock().unwrap().clock = Some(begin);
                println!("START {:.3} fps={fps} warm={warm}", epoch() + warm as f64);
                loop {
                    for (offset, u) in units.iter().enumerate() {
                        if stop.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        let deadline = origin + Duration::from_secs_f64(tick as f64 / fps as f64);
                        thread::sleep(deadline.saturating_duration_since(Instant::now()));
                        if end.is_some_and(|v| Instant::now() >= v) {
                            return Ok(());
                        }
                        let index = tick;
                        tick += 1;
                        if !sync && !u.idr {
                            continue;
                        }
                        if decoder.as_ref().is_none_or(|d| d.config != u.config) {
                            let session = Instant::now();
                            decoder = Some(Decoder::open(&u.config, pixel)?);
                            shared.lock().unwrap().sessions += 1;
                            if trace {
                                println!("SESSION {index} {}", session.elapsed().as_nanos());
                            }
                        }
                        let start = Instant::now();
                        let result = decoder.as_mut().ok_or("세션 없음")?.decode(u, index, fps);
                        let ready = Instant::now();
                        let mut s = shared.lock().unwrap();
                        let locked = Instant::now();
                        let occupied = s.latest.is_some();
                        let measured = start >= begin;
                        if measured {
                            s.requests += 1
                        }
                        match result {
                            Ok(buffer) => {
                                sync = true;
                                if measured {
                                    s.size = Some(u.config.size);
                                    s.decoded.add(ready - start)
                                }
                                if s.latest
                                    .replace(Picture {
                                        index,
                                        buffer,
                                        start,
                                        ready,
                                    })
                                    .is_some_and(|old| old.start >= begin)
                                {
                                    s.skips += 1
                                }
                                s.queue_peak = 1;
                                // 1칸의 알림에는 프레임을 보관하지 않는다.
                                let _ = notify.try_send(());
                                if trace {
                                    let sessions = s.sessions;
                                    drop(s);
                                    // 파일 경로나 화상 대신 단조 시계의 구간(ns)과 프레임 상태만 기록한다.
                                    println!(
                                        "FRAME {index} {offset} {sessions} {} {} {:.6} {} {} {} {}",
                                        u8::from(measured),
                                        u8::from(occupied),
                                        epoch(),
                                        (start - deadline).as_nanos(),
                                        (ready - start).as_nanos(),
                                        (locked - ready).as_nanos(),
                                        locked.elapsed().as_nanos()
                                    );
                                }
                            }
                            Err(e) => {
                                s.errors += 1;
                                if s.errors >= 5 || u.idr {
                                    return Err(e);
                                }
                                sync = false;
                                decoder = None;
                            }
                        }
                    }
                    if !repeat.load(Ordering::Acquire) {
                        return Ok(());
                    }
                }
            };
            let result = run();
            let mut s = shared.lock().unwrap();
            s.error = result.err();
            s.end = Some(Instant::now());
            s.eof = true;
            let _ = notify.try_send(());
        }));
        p
    }
    pub fn retire(mut self) {
        self.stop.store(true, Ordering::Release);
        // 파일 읽기나 디코더 정리를 UI에서 기다리지 않는다. 작업자는 Arc만 소유한다.
        self.worker.take();
    }
    // 제한 시간 종료가 가림과 겹쳐도 복원을 무한 대기하지 않는다.
    pub fn finish_hidden(&self) -> bool {
        let mut s = self.shared.lock().unwrap();
        if !s.eof {
            return false;
        }
        if let Some(p) = s.latest.take()
            && s.clock.is_some_and(|begin| p.start >= begin)
        {
            s.skips += 1;
        }
        true
    }
    pub fn take(&self) -> Option<Picture> {
        self.shared.lock().unwrap().latest.take()
    }
    pub fn submit(&mut self, p: &Picture, started: Instant) -> bool {
        let now = Instant::now();
        if self
            .shared
            .lock()
            .unwrap()
            .clock
            .is_some_and(|begin| p.start >= begin)
        {
            if self.trace {
                if self.visibility.is_none()
                    && matches!(
                        std::env::var("MOTE_RENDERER").as_deref(),
                        Ok("gpui" | "mtk" | "integrated") | Err(_)
                    )
                {
                    crate::metal::watch();
                }
                println!("DELIVER {} {:.6}", p.index, epoch());
                if self
                    .visibility
                    .is_none_or(|v| now.duration_since(v).as_secs() >= 1)
                {
                    self.visibility = Some(now);
                    println!("VISIBLE {} {}", p.index, u8::from(crate::metal::visible()));
                }
                println!(
                    "VIEW {} {} {} {}",
                    p.index,
                    (started - p.ready).as_nanos(),
                    (now - started).as_nanos(),
                    (now - p.ready).as_nanos()
                );
            }
            self.prep.add(now - started);
            self.total.add(now - p.start);
            return true;
        }
        false
    }
    pub fn tracing(&self) -> bool {
        self.trace
    }
    pub fn successful(&self) -> bool {
        let s = self.shared.lock().unwrap();
        s.error.is_none() && s.errors == 0 && s.decoded.count > 0
    }
    pub fn finished(&self) -> bool {
        let s = self.shared.lock().unwrap();
        s.eof && s.latest.is_none()
    }
    pub fn error(&self) -> Option<&'static str> {
        self.shared.lock().unwrap().error
    }
    pub fn status(&self) -> String {
        let s = self.shared.lock().unwrap();
        if let Some(e) = s.error {
            return format!("오류 · {e}");
        }
        let secs = s
            .clock
            .map_or(0., |t| {
                s.end
                    .unwrap_or_else(Instant::now)
                    .saturating_duration_since(t)
                    .as_secs_f64()
            })
            .max(1. / self.fps as f64);
        let label = match s.size {
            None => "준비 중".to_owned(),
            Some((w, h)) => format!(
                "{}HW · {} · {w}×{h}",
                if s.eof { "종료 · " } else { "" },
                if self.pixel == crate::decoder::FULL {
                    "420f"
                } else {
                    "420v"
                }
            ),
        };
        format!(
            "{label}    디코딩 {:.1} FPS / {:.2} ms    제출 {:.1} FPS    준비 {:.2} ms    교체 {}    오류 {}",
            s.decoded.count as f64 / secs,
            s.decoded.avg(),
            self.prep.count as f64 / secs,
            self.prep.avg(),
            s.skips,
            s.errors
        )
    }
    pub fn report(&mut self) {
        let mut s = self.shared.lock().unwrap();
        let t = s.clock.map_or(0., |v| v.elapsed().as_secs_f64());
        let dec = s.decoded.summary();
        println!(
            "END {:.3} seconds={t:.4} requests={} decoded={} submitted={} next={} skips={} errors={} peak={} sessions={} decode={dec} prep={} total={} failure={:?}",
            epoch(),
            s.requests,
            s.decoded.count,
            { self.prep.count },
            self.callbacks,
            s.skips,
            s.errors,
            s.queue_peak,
            s.sessions,
            self.prep.summary(),
            self.total.summary(),
            s.error
        );
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::{FULL, VIDEO};
    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../local/vt")
            .join(name)
    }
    #[test]
    #[ignore = "Apple 하드웨어와 로컬 합성 영상 필요"]
    fn changed_parameters_and_invalid_sample() {
        let mut data = std::fs::read(fixture("1920-tv.h264")).unwrap();
        data.extend(std::fs::read(fixture("2560-pc.h264")).unwrap());
        let mut units = annex::parse(&data).unwrap();
        assert_eq!(units.len(), 240);
        assert!(Arc::ptr_eq(&units[0].config, &units[60].config));
        assert_ne!(units[0].config, units[120].config);
        for pixel in [FULL, VIDEO] {
            let mut decoder = None::<Decoder>;
            let mut count = 0;
            for (i, u) in units.iter().enumerate() {
                if decoder.as_ref().is_none_or(|d| d.config != u.config) {
                    assert!(u.idr);
                    decoder = Some(Decoder::open(&u.config, pixel).unwrap());
                    count += 1;
                }
                let frame = decoder.as_mut().unwrap().decode(u, i as i64, 60).unwrap();
                let w = objc2_core_video::CVPixelBufferGetWidth(&frame.0);
                assert_eq!(w, if i < 120 { 1920 } else { 2560 });
            }
            assert_eq!(count, 2);
        }
        let mut decoder = Decoder::open(&units[0].config, FULL).unwrap();
        decoder.decode(&units[0], 0, 60).unwrap();
        units[1].bytes = vec![0, 0, 0, 50, 65, 0];
        assert!(decoder.decode(&units[1], 1, 60).is_err());
        drop(decoder);
        let mut decoder = Decoder::open(&units[60].config, FULL).unwrap();
        decoder.decode(&units[60], 60, 60).unwrap();
    }

    #[test]
    #[ignore = "Apple 하드웨어와 로컬 합성 영상 필요"]
    fn bounded_slow_consumer() {
        let player = Player::new(fixture("1920-tv.h264"), 60, FULL, None, false);
        let timeout = Instant::now() + Duration::from_secs(10);
        while !player.shared.lock().unwrap().eof {
            assert!(Instant::now() < timeout);
            thread::sleep(Duration::from_millis(30));
        }
        assert!(player.successful());
        let s = player.shared.lock().unwrap();
        assert_eq!((s.requests, s.queue_peak, s.skips), (120, 1, 119));
        drop(s);
        assert!(player.take().is_some());
        assert!(player.take().is_none());
        assert!(player.finished());
    }

    #[test]
    #[ignore = "Apple 하드웨어와 로컬 합성 영상 필요"]
    fn hidden_eof_accounts_last_slot_once() {
        let player = Player::new(fixture("1920-tv.h264"), 60, FULL, None, false);
        let timeout = Instant::now() + Duration::from_secs(10);
        while !player.finish_hidden() {
            assert!(Instant::now() < timeout);
            thread::sleep(Duration::from_millis(30));
        }
        assert!(player.successful());
        assert!(player.finish_hidden());
        assert!(player.finished());
        assert_eq!(player.shared.lock().unwrap().skips, 120);
    }
}
