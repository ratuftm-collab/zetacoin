use std::time::{Duration, Instant};

/// Scheduler for mining template refresh and timing events.
#[derive(Clone, Debug)]
pub struct MiningScheduler {
    refresh_interval: Duration,
    last_refresh: Instant,
}

impl MiningScheduler {
    /// Create a new mining scheduler with the given refresh interval.
    pub fn new(refresh_interval: Duration) -> Self {
        Self {
            refresh_interval,
            last_refresh: Instant::now(),
        }
    }

    /// Check whether the template should be refreshed.
    pub fn should_refresh(&self) -> bool {
        Instant::now().duration_since(self.last_refresh) >= self.refresh_interval
    }

    /// Mark the template as refreshed.
    pub fn refresh(&mut self) {
        self.last_refresh = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn scheduler_refreshes_after_interval() {
        let mut scheduler = MiningScheduler::new(Duration::from_millis(10));
        assert!(!scheduler.should_refresh());
        sleep(Duration::from_millis(20));
        assert!(scheduler.should_refresh());
        scheduler.refresh();
        assert!(!scheduler.should_refresh());
    }
}
