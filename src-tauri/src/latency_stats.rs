//! Hotkey → popup-visible latency samples (durations only, never content).

/// Summary over all samples recorded so far.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatencySummary {
    pub count: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

#[derive(Debug, Default)]
pub struct LatencyStats {
    samples_ms: Vec<f64>,
}

/// A summary is produced every this many samples.
const SUMMARY_EVERY: usize = 10;

impl LatencyStats {
    /// Records a sample; returns a summary every `SUMMARY_EVERY` samples.
    pub fn record(&mut self, ms: f64) -> Option<LatencySummary> {
        self.samples_ms.push(ms);
        self.samples_ms
            .len()
            .is_multiple_of(SUMMARY_EVERY)
            .then(|| self.summary())
    }

    pub fn summary(&self) -> LatencySummary {
        let mut sorted = self.samples_ms.clone();
        sorted.sort_by(f64::total_cmp);
        LatencySummary {
            count: sorted.len(),
            p50_ms: percentile(&sorted, 50.0),
            p95_ms: percentile(&sorted, 95.0),
            max_ms: sorted.last().copied().unwrap_or(0.0),
        }
    }
}

/// Nearest-rank percentile over an ascending slice (0.0 when empty).
fn percentile(sorted: &[f64], pct: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((pct / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

#[cfg(test)]
mod tests {
    use super::{LatencyStats, percentile};

    #[test]
    fn nearest_rank_percentiles() {
        let sorted: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&sorted, 50.0), 50.0);
        assert_eq!(percentile(&sorted, 95.0), 95.0);
        assert_eq!(percentile(&[7.0], 95.0), 7.0);
        assert_eq!(percentile(&[], 95.0), 0.0);
    }

    #[test]
    fn summarizes_every_ten_samples() {
        let mut stats = LatencyStats::default();
        for i in 1..10 {
            assert!(stats.record(f64::from(i)).is_none());
        }
        let summary = stats.record(100.0).expect("10th sample yields a summary");
        assert_eq!(summary.count, 10);
        assert_eq!(summary.p50_ms, 5.0);
        assert_eq!(summary.p95_ms, 100.0);
        assert_eq!(summary.max_ms, 100.0);
    }
}
