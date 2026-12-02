//! Mergeable duration histograms.
//!
//! Percentiles from separate periods may not be averaged. These histograms have
//! fixed bucket boundaries, so merging two periods' counts yields the same
//! distribution as collecting them together, and a percentile is reported as an
//! upper bucket bound with an explicit approximation note.

/// Basis-point scale for percentiles (10,000 = p100).
pub const PERCENTILE_SCALE: u32 = 10_000;

/// Upper bounds of the finite histogram buckets, in milliseconds.
const BOUNDS_MS: [u64; 15] = [
    50, 100, 250, 500, 1_000, 2_500, 5_000, 10_000, 30_000, 60_000, 120_000, 300_000, 600_000,
    1_800_000, 3_600_000,
];

/// Rejection reasons for percentile requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistogramError {
    /// The percentile must be within 0..=10,000 basis points.
    PercentileOutOfRange {
        /// The rejected basis-point value.
        basis_points: u32,
    },
}

impl core::fmt::Display for HistogramError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::PercentileOutOfRange { basis_points } => write!(
                formatter,
                "percentile must be within 0..={PERCENTILE_SCALE} basis points, got {basis_points}"
            ),
        }
    }
}

impl core::error::Error for HistogramError {}

/// A bounded, mergeable duration histogram.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DurationHistogram {
    /// Views where the duration fell in bracket `i`: value <= `BOUNDS_MS[i]` and
    /// greater than the previous bound. The final bucket is the open tail.
    buckets: [u64; BOUNDS_MS.len() + 1],
    samples: u64,
    total_ms: u128,
}

impl DurationHistogram {
    /// An empty histogram.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe one duration in milliseconds.
    pub fn observe(&mut self, duration_ms: u64) {
        let index = BOUNDS_MS
            .iter()
            .position(|bound| duration_ms <= *bound)
            .unwrap_or(BOUNDS_MS.len());
        self.buckets[index] = self.buckets[index].saturating_add(1);
        self.samples = self.samples.saturating_add(1);
        self.total_ms = self.total_ms.saturating_add(u128::from(duration_ms));
    }

    /// Merge another histogram into this one. Merging is commutative and
    /// associative over the counts, so periods can be combined without storing
    /// raw samples.
    pub fn merge(&mut self, other: &Self) {
        for (index, count) in other.buckets.iter().enumerate() {
            self.buckets[index] = self.buckets[index].saturating_add(*count);
        }
        self.samples = self.samples.saturating_add(other.samples);
        self.total_ms = self.total_ms.saturating_add(other.total_ms);
    }

    /// Number of observations.
    #[must_use]
    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// Sum of observed milliseconds.
    #[must_use]
    pub fn total_ms(&self) -> u128 {
        self.total_ms
    }

    /// Observed counts by bucket, including the open tail.
    #[must_use]
    pub fn buckets(&self) -> &[u64] {
        &self.buckets
    }

    /// The bucket upper bounds; the last bucket is open-ended.
    #[must_use]
    pub fn bounds_ms(&self) -> &'static [u64] {
        &BOUNDS_MS
    }

    /// Approximate upper bound of the requested percentile.
    ///
    /// Returns `None` for an empty histogram or when the percentile falls in the
    /// open tail (above the largest bound); the caller reports "above 1 h" rather
    /// than inventing a number. The value is an upper bucket bound, not an
    /// interpolated observation.
    ///
    /// # Errors
    /// Returns [`HistogramError::PercentileOutOfRange`] outside 0..=10,000 bp.
    pub fn percentile_upper_bound(&self, basis_points: u32) -> Result<Option<u64>, HistogramError> {
        if basis_points > PERCENTILE_SCALE {
            return Err(HistogramError::PercentileOutOfRange { basis_points });
        }
        if self.samples == 0 {
            return Ok(None);
        }
        // ceil(samples * basis_points / 10,000), at least one sample.
        let scaled = u128::from(self.samples) * u128::from(basis_points);
        let target = u64::try_from(scaled.div_ceil(u128::from(PERCENTILE_SCALE)))
            .unwrap_or(u64::MAX)
            .max(1);
        let mut cumulative = 0_u64;
        for (index, count) in self.buckets.iter().enumerate() {
            cumulative = cumulative.saturating_add(*count);
            if cumulative >= target {
                return Ok(BOUNDS_MS.get(index).copied());
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_are_upper_bucket_bounds() {
        let mut histogram = DurationHistogram::new();
        for duration in [10, 20, 400, 900, 1_500] {
            histogram.observe(duration);
        }
        assert_eq!(histogram.samples(), 5);
        assert_eq!(histogram.total_ms(), 2_830);
        // p50 falls in the 500 ms bucket, p90 in the 2.5 s bucket.
        assert_eq!(
            histogram.percentile_upper_bound(5_000).expect("valid"),
            Some(500)
        );
        assert_eq!(
            histogram.percentile_upper_bound(9_000).expect("valid"),
            Some(2_500)
        );
        assert_eq!(
            histogram.percentile_upper_bound(0).expect("valid"),
            Some(50)
        );
    }

    #[test]
    fn merging_equals_collecting_together() {
        let mut split = DurationHistogram::new();
        let mut first = DurationHistogram::new();
        first.observe(100);
        first.observe(200_000);
        let mut second = DurationHistogram::new();
        second.observe(400);
        split.merge(&first);
        split.merge(&second);

        let mut together = DurationHistogram::new();
        for duration in [100, 200_000, 400] {
            together.observe(duration);
        }
        assert_eq!(split, together);
        assert_eq!(
            split.percentile_upper_bound(9_500).expect("valid"),
            together.percentile_upper_bound(9_500).expect("valid")
        );
    }

    #[test]
    fn open_tail_and_empty_histograms_are_not_numbers() {
        let empty = DurationHistogram::new();
        assert_eq!(empty.percentile_upper_bound(5_000).expect("valid"), None);
        let mut long = DurationHistogram::new();
        long.observe(7_200_000);
        assert_eq!(long.percentile_upper_bound(5_000).expect("valid"), None);
    }

    #[test]
    fn out_of_range_percentile_is_rejected() {
        let histogram = DurationHistogram::new();
        assert_eq!(
            histogram.percentile_upper_bound(10_001),
            Err(HistogramError::PercentileOutOfRange {
                basis_points: 10_001
            })
        );
    }
}
