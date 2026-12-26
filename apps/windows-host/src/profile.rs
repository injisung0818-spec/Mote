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
    pub fn observe(&mut self, pts: u64) {
        if let Some(last) = self.last {
            if last == pts {
                self.duplicates += 1;
                return;
            }
            if last > pts {
                self.backwards += 1;
                return;
            }
            self.intervals
                .record(Duration::from_nanos((pts - last).saturating_mul(100)))
        }
        self.last = Some(pts);
        self.unique += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gaps_do_not_invent_frames() {
        let mut clock = Clock::default();
        for pts in [10, 10, 9, 166677, 10_166_677] {
            clock.observe(pts)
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
