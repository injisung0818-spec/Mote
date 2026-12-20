use std::time::Duration;

#[derive(Default)]
pub struct Metrics {
    pub frames: u64,
    total: Duration,
    longest: Duration,
}

impl Metrics {
    pub fn record(&mut self, acquisition: Duration) {
        self.frames += 1;
        self.total += acquisition;
        self.longest = self.longest.max(acquisition);
    }

    pub fn report(&self, elapsed: Duration) -> Option<String> {
        if self.frames == 0 || elapsed.is_zero() {
            return None;
        }
        let count = self.frames as f64;
        Some(format!(
            "경과 {:.3}초 | {} 프레임 | 평균 {:.2} FPS | 수집 평균 {:.3} ms | 최대 {:.3} ms",
            elapsed.as_secs_f64(),
            self.frames,
            count / elapsed.as_secs_f64(),
            self.total.as_secs_f64() * 1000.0 / count,
            self.longest.as_secs_f64() * 1000.0
        ))
    }
}

#[derive(Debug, PartialEq)]
pub enum Action {
    Skip,
    Resize,
    Deliver,
}

pub fn classify(pool: (i32, i32), content: (i32, i32)) -> Action {
    if content.0 <= 0 || content.1 <= 0 {
        Action::Skip
    } else if content != pool {
        Action::Resize
    } else {
        Action::Deliver
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_empty_samples_and_uses_wall_time() {
        let mut metrics = Metrics::default();
        assert!(metrics.report(Duration::from_secs(1)).is_none());
        metrics.record(Duration::from_micros(500));
        metrics.record(Duration::from_micros(1500));
        assert!(metrics.report(Duration::ZERO).is_none());
        let text = metrics.report(Duration::from_millis(500)).unwrap();
        assert!(text.contains("4.00 FPS"));
        assert!(text.contains("1.000 ms"));
        assert!(text.contains("1.500 ms"));
    }

    #[test]
    fn never_delivers_partial_or_empty_frames() {
        let pool = (1920, 1080);
        assert_eq!(classify(pool, pool), Action::Deliver);
        for size in [(1280, 1080), (1920, 1200)] {
            assert_eq!(classify(pool, size), Action::Resize);
        }
        for size in [(0, 1080), (1920, -1)] {
            assert_eq!(classify(pool, size), Action::Skip);
        }
    }
}
