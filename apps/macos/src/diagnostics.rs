use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub fn epoch() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

pub struct Stats {
    pub start: Instant,
    pub slots: usize,
    pub generated: usize,
    pub submitted: usize,
    pub callbacks: usize,
    pub failures: usize,
    pub total: f64,
    pub samples: Vec<f64>,
}
impl Stats {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            slots: 0,
            generated: 0,
            submitted: 0,
            callbacks: 0,
            failures: 0,
            total: 0.,
            samples: Vec::new(),
        }
    }
    pub fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }
    pub fn mean(&self) -> f64 {
        self.total / self.submitted.max(1) as f64
    }
    pub fn report(&mut self, width: usize, fps: usize, image: bool) {
        let elapsed = self.elapsed();
        self.samples.sort_unstable_by(f64::total_cmp);
        let p = |n: usize| {
            self.samples
                .get((self.samples.len() * n).div_ceil(100).saturating_sub(1))
                .copied()
                .unwrap_or(f64::NAN)
        };
        println!(
            "END {:.3} image={image} {width}/{fps} seconds={elapsed:.4} generated={} submitted={} next={} fps={:.2} missed={} errors={} mean={:.4} p50={:.4} p95={:.4} max={:.4}",
            epoch(),
            self.generated,
            self.submitted,
            self.callbacks,
            self.submitted as f64 / elapsed,
            self.slots - self.submitted,
            self.failures,
            self.mean(),
            p(50),
            p(95),
            p(100)
        );
    }
}
