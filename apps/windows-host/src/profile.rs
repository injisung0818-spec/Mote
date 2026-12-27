//! 고정 크기 히스토그램. 한 프레임의 기록 비용과 장시간 메모리 사용량을 제한한다.
use std::time::Duration;

#[derive(Default)]
pub struct Times {
    bins: Vec<u32>,
    count: u64,
    sum: u128,
    max: u128,
    tails: [u64; 3],
}

impl Times {
    pub fn record(&mut self, duration: Duration) {
        let ns = duration.as_nanos();
        let us = (ns / 1000).min(1_000_000) as usize;
        let bin = match us {
            0..10_000 => us,
            10_000..100_000 => 10_000 + (us - 10_000) / 10,
            _ => 19_000 + (us - 100_000) / 1000,
        };
        if self.bins.is_empty() {
            self.bins.resize(19_901, 0)
        }
        self.bins[bin] += 1;
        self.count += 1;
        self.sum += ns;
        self.max = self.max.max(ns);
        for (n, t) in self
            .tails
            .iter_mut()
            .zip([16_670_000, 33_330_000, 100_000_000])
        {
            *n += u64::from(ns > t)
        }
    }
    pub fn summary(&self) -> Option<[f64; 4]> {
        (self.count > 0).then(|| {
            [
                self.sum as f64 / self.count as f64 / 1e6,
                self.percentile(50),
                self.percentile(95),
                self.max as f64 / 1e6,
            ]
        })
    }
    fn percentile(&self, p: u64) -> f64 {
        let rank = (self.count * p).div_ceil(100);
        let mut seen = 0;
        for (i, n) in self.bins.iter().enumerate() {
            seen += u64::from(*n);
            if seen >= rank {
                let us = match i {
                    0..10_000 => i,
                    10_000..19_000 => 10_000 + (i - 10_000) * 10,
                    _ => 100_000 + (i - 19_000) * 1000,
                };
                return us as f64 / 1000.;
            }
        }
        f64::NAN
    }
    pub fn print(&self, label: &str) {
        if self.count == 0 {
            return;
        }
        println!(
            "{label} (ms) n={} 평균 {:.4} p50 {:.4} p95 {:.4} p99 {:.4} 최대 {:.4} 초과(16.67/33.33/100) {:?}",
            self.count,
            self.sum as f64 / self.count as f64 / 1e6,
            self.percentile(50),
            self.percentile(95),
            self.percentile(99),
            self.max as f64 / 1e6,
            self.tails
        )
    }
}

#[derive(Default)]
pub struct Clock {
    last: Option<u64>,
    pub unique: u64,
    pub duplicates: u64,
    pub backwards: u64,
    pub intervals: Times,
}
impl Clock {
    pub fn observe(&mut self, pts: u64) -> Option<Duration> {
        let previous = self.last;
        if let Some(last) = self.last {
            if last == pts {
                self.duplicates += 1;
                return None;
            }
            if last > pts {
                self.backwards += 1;
                return None;
            }
            self.intervals
                .record(Duration::from_nanos((pts - last).saturating_mul(100)))
        }
        self.last = Some(pts);
        self.unique += 1;
        previous.map(|last| Duration::from_nanos((pts - last).saturating_mul(100)))
    }
}

/// 획득 시각과 합성 PTS의 차이를 부호 있는 100 ns 단위로 유지한다.
pub fn frame_delta(counter: i64, frequency: i64, pts: u64) -> Option<i128> {
    if frequency <= 0 || counter < 0 {
        return None;
    }
    Some(i128::from(counter) * 10_000_000 / i128::from(frequency) - i128::from(pts))
}

pub fn frame_age(counter: i64, frequency: i64, pts: u64) -> Option<Duration> {
    let delta = frame_delta(counter, frequency, pts)?;
    Some(Duration::from_nanos(u64::try_from(delta * 100).ok()?))
}

#[derive(Default, Clone, Copy)]
pub struct Point {
    pub offset: Duration,
    pub callback_gap: Duration,
    pub queue: Duration,
    pub pts_gap: Duration,
    pub age: Option<Duration>,
    pub prior_work: Duration,
}

impl Point {
    pub fn print(&self, reason: &str) {
        println!(
            "{reason} | 측정 시작 후 {:.4}초 | PTS 간격 {:?} | 콜백 간격 {:?} | 알림 대기 {:?} | 합성→획득 {:?} | 직전 처리 {:?}",
            self.offset.as_secs_f64(),
            self.pts_gap,
            self.callback_gap,
            self.queue,
            self.age,
            self.prior_work
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qpc_matches_pts_units() {
        assert_eq!(
            frame_age(24_000_000, 12_000_000, 19_990_000),
            Some(Duration::from_millis(1))
        );
        assert_eq!(frame_delta(1, 10_000_000, 2), Some(-1));
        assert_eq!(frame_delta(1, 0, 2), None);
        for (count, freq, pts) in [(0, 0, 0), (-1, 1, 1), (1, 10_000_000, 2)] {
            assert_eq!(frame_age(count, freq, pts), None)
        }
    }
    #[test]
    fn gaps_do_not_invent_frames() {
        let mut clock = Clock::default();
        for pts in [10, 10, 9, 166677, 10_166_677] {
            let _ = clock.observe(pts);
        }
        assert_eq!((clock.unique, clock.duplicates, clock.backwards), (3, 1, 1));
        assert_eq!(clock.intervals.percentile(50), 16.66);
        assert_eq!(clock.intervals.percentile(99), 1000.);
    }
    #[test]
    fn bounded_histogram_counts_strict_thresholds() {
        let mut times = Times::default();
        for us in [16_670, 33_330, 100_000, 2_000_000] {
            times.record(Duration::from_micros(us))
        }
        assert_eq!(times.tails, [3, 2, 1]);
        assert_eq!(times.max, 2_000_000_000);
        assert_eq!(times.percentile(50), 33.33);
        assert_eq!(times.bins.len(), 19901);
    }
}
