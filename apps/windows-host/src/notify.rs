//! 프레임이나 COM 참조 대신 콜백 시각만 풀의 크기만큼 보관한다.
use std::{
    collections::VecDeque,
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

pub const CAPACITY: usize = 2;
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub arrivals: u64,
    pub full: u64,
    pub peak: usize,
}
#[derive(Default)]
struct State {
    queue: VecDeque<(Instant, bool, Option<i64>)>,
    counts: Counts,
}
#[derive(Default)]
pub struct Notifications {
    state: Mutex<State>,
    wake: Condvar,
}
impl Notifications {
    pub fn push(&self, time: Instant, measure: bool, qpc: Option<i64>) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if measure {
            s.counts.arrivals += 1;
        }
        if s.queue.len() == CAPACITY {
            if measure {
                s.counts.full += 1
            }
            return;
        }
        s.queue.push_back((time, measure, qpc));
        if measure {
            s.counts.peak = s.counts.peak.max(s.queue.len())
        }
        drop(s);
        self.wake.notify_one();
    }
    pub fn take(&self, timeout: Duration) -> Option<(Instant, bool, Option<i64>)> {
        let s = self.state.lock().unwrap();
        let (mut s, _) = self
            .wake
            .wait_timeout_while(s, timeout, |s| s.queue.is_empty())
            .unwrap();
        s.queue.pop_front()
    }
    pub fn counts(&self) -> Counts {
        self.state.lock().unwrap().counts
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_fifo_excludes_warmup() {
        let q = Notifications::default();
        let now = Instant::now();
        q.push(now, false, None);
        q.push(now, true, Some(42));
        q.push(now, true, Some(43));
        assert_eq!(
            q.counts(),
            Counts {
                arrivals: 2,
                full: 1,
                peak: 2
            }
        );
        assert_eq!(q.take(Duration::ZERO), Some((now, false, None)));
        assert_eq!(q.take(Duration::ZERO), Some((now, true, Some(42))));
        assert!(q.take(Duration::ZERO).is_none());
    }
}
