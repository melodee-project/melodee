//! Exact Acclaim arithmetic (ADR-0108).
//!
//! Acclaim is a weighted recognition score, not a quality or ownership fact.
//! This module deliberately contains the only scoring implementation and uses
//! fixed-point integers plus a 256-bit unsigned integer square root. No floating
//! point conversion participates in the calculation.

#![forbid(unsafe_code)]

use uuid::Uuid;

/// Maximum supported published rank.
pub const MAX_RANK: u32 = 10_000_000;
/// Decimal places in a stored score unit.
pub const SCORE_DECIMALS: u32 = 6;
/// One whole point in micro-points.
pub const SCORE_ONE: i64 = 1_000_000;
/// Maximum weight in four-decimal scaled units (`10.0000`).
pub const MAX_WEIGHT_SCALED: u32 = 100_000;
/// Weight scale: four decimal places.
pub const WEIGHT_DECIMALS: u32 = 4;

/// A bounded `[0, 10]` weight stored to four decimal places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Weight(u32);

impl Weight {
    /// Zero weight.
    pub const ZERO: Self = Self(0);
    /// One whole unit (`1.0000`).
    pub const ONE: Self = Self(10_000);
    /// Maximum (`10.0000`).
    pub const MAX: Self = Self(MAX_WEIGHT_SCALED);

    /// Construct from a four-decimal scaled value.
    ///
    /// # Errors
    /// Rejects values above ten.
    pub fn from_scaled(value: u32) -> Result<Self, AcclaimError> {
        if value > MAX_WEIGHT_SCALED {
            return Err(AcclaimError::WeightOutOfRange);
        }
        Ok(Self(value))
    }

    /// The four-decimal scaled value.
    #[must_use]
    pub const fn scaled(self) -> u32 {
        self.0
    }

    /// Parse a decimal weight without floating point.
    ///
    /// Accepts one to four decimal places, no exponent, no sign and a value in
    /// `0..=10`. Surplus precision is rejected rather than rounded.
    ///
    /// # Errors
    /// Returns [`AcclaimError::WeightSyntax`] for malformed or over-precise
    /// text and [`AcclaimError::WeightOutOfRange`] above ten.
    pub fn parse(value: &str) -> Result<Self, AcclaimError> {
        let value = value.trim();
        if value.is_empty() || value.starts_with('+') || value.starts_with('-') {
            return Err(AcclaimError::WeightSyntax);
        }
        let (whole, fraction) = match value.split_once('.') {
            Some(parts) => parts,
            None => (value, ""),
        };
        if whole.is_empty() || !whole.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(AcclaimError::WeightSyntax);
        }
        if fraction.len() > WEIGHT_DECIMALS as usize
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(AcclaimError::WeightSyntax);
        }
        let whole: u32 = whole.parse().map_err(|_| AcclaimError::WeightOutOfRange)?;
        if whole > 10 {
            return Err(AcclaimError::WeightOutOfRange);
        }
        let mut fractional = 0_u32;
        for (index, byte) in fraction.bytes().enumerate() {
            fractional +=
                u32::from(byte - b'0') * 10_u32.pow(u32::try_from(3 - index).unwrap_or(0));
        }
        let scaled = whole
            .checked_mul(10_000)
            .and_then(|value| value.checked_add(fractional))
            .ok_or(AcclaimError::WeightOutOfRange)?;
        Self::from_scaled(scaled)
    }

    /// Effective weight as the product of Curation and Source weights, scaled by
    /// `10^8`.
    #[must_use]
    pub fn effective_scaled(self, source: Self) -> u64 {
        u64::from(self.0) * u64::from(source.0)
    }
}

/// Why a scoring input or arithmetic operation was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcclaimError {
    /// Weight text was not a plain decimal with at most four decimal places.
    WeightSyntax,
    /// Weight was above ten.
    WeightOutOfRange,
    /// Published rank was zero or above [`MAX_RANK`].
    RankOutOfRange,
    /// An arithmetic result could not be represented by the API score type.
    ArithmeticOverflow,
}

impl core::fmt::Display for AcclaimError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WeightSyntax => {
                formatter.write_str("weight must be a plain decimal with at most 4 decimals")
            }
            Self::WeightOutOfRange => formatter.write_str("weight must be between 0 and 10"),
            Self::RankOutOfRange => {
                formatter.write_str("published rank must be between 1 and 10000000")
            }
            Self::ArithmeticOverflow => formatter.write_str("acclaim arithmetic overflow"),
        }
    }
}

impl core::error::Error for AcclaimError {}

/// Compute one Curation/Reference contribution in micro-points.
///
/// `rank` is the exact published rank. `None` means a confirmed unranked or
/// named-tier inclusion. `scored == false` yields zero regardless of evidence.
///
/// # Errors
/// Rejects an invalid rank.
pub fn contribution_micros(
    curation_weight: Weight,
    source_weight: Weight,
    rank: Option<u32>,
    scored: bool,
) -> Result<i64, AcclaimError> {
    if !scored {
        return Ok(0);
    }
    let effective = curation_weight.effective_scaled(source_weight);
    if effective == 0 {
        return Ok(0);
    }
    let rank = match rank {
        Some(rank) if (1..=MAX_RANK).contains(&rank) => Some(u64::from(rank)),
        Some(_) => return Err(AcclaimError::RankOutOfRange),
        None => None,
    };
    let mut total = U256::from_u64(effective).mul_pow10(25);
    if let Some(rank) = rank {
        let x = 90_u128
            .checked_mul(u128::from(effective))
            .ok_or(AcclaimError::ArithmeticOverflow)?;
        let squared = x.checked_mul(x).ok_or(AcclaimError::ArithmeticOverflow)?;
        let numerator = U256::from_u128(squared).mul_pow10(48).div_small(rank).0;
        total = total.add(numerator.isqrt());
    }
    let rounded = total.add(U256::from_u64(5).mul_pow10(25));
    let mut quotient = rounded;
    for _ in 0..26 {
        quotient = quotient.div_small(10).0;
    }
    let value = quotient.to_u64().ok_or(AcclaimError::ArithmeticOverflow)?;
    i64::try_from(value).map_err(|_| AcclaimError::ArithmeticOverflow)
}

/// Format exact micro-points with six decimal places.
#[must_use]
pub fn format_micros(score_micros: i64) -> String {
    let sign = if score_micros < 0 { "-" } else { "" };
    let absolute = score_micros.unsigned_abs();
    let whole = absolute / 1_000_000;
    let fraction = absolute % 1_000_000;
    format!("{sign}{whole}.{fraction:06}")
}

/// Format micro-points for display with two decimals, rounding half up.
#[must_use]
pub fn format_two_decimals(score_micros: i64) -> String {
    let sign = if score_micros < 0 { "-" } else { "" };
    let absolute = score_micros.unsigned_abs();
    let rounded = (absolute + 5_000) / 10_000;
    let whole = rounded / 100;
    let fraction = rounded % 100;
    format!("{sign}{whole}.{fraction:02}")
}

/// One input to competition ranking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankInput {
    /// Public reference identity, used as the final stable key.
    pub reference_id: Uuid,
    /// Exact total in micro-points.
    pub score_micros: i64,
    /// Number of contributing Curation memberships.
    pub curation_count: u32,
    /// Best known exact rank, if any.
    pub best_rank: Option<u32>,
}

/// A ranked row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankedScore {
    /// Public reference identity.
    pub reference_id: Uuid,
    /// Exact total in micro-points.
    pub score_micros: i64,
    /// Competition rank (equal scores share a rank; positions skip).
    pub rank: u32,
}

/// Sort peers and apply competition ranking (`1, 2, 2, 4`).
///
/// Peers are ordered by exact score descending, contributing Curation count
/// descending, best known rank ascending (unknown last), then stable public
/// reference identity. Equal scores share a rank.
#[must_use]
pub fn competition_ranks(mut rows: Vec<RankInput>) -> Vec<RankedScore> {
    rows.sort_by(|left, right| {
        right
            .score_micros
            .cmp(&left.score_micros)
            .then_with(|| right.curation_count.cmp(&left.curation_count))
            .then_with(|| {
                left.best_rank
                    .unwrap_or(u32::MAX)
                    .cmp(&right.best_rank.unwrap_or(u32::MAX))
            })
            .then_with(|| left.reference_id.cmp(&right.reference_id))
    });
    let mut result = Vec::with_capacity(rows.len());
    let mut previous_score = None;
    let mut previous_rank = 0_u32;
    for (index, row) in rows.into_iter().enumerate() {
        let position = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let rank = if previous_score == Some(row.score_micros) {
            previous_rank
        } else {
            position
        };
        previous_score = Some(row.score_micros);
        previous_rank = rank;
        result.push(RankedScore {
            reference_id: row.reference_id,
            score_micros: row.score_micros,
            rank,
        });
    }
    result
}

/// Whether a row qualifies for a proposed Top 1% cohort distinction.
///
/// Requires at least 100 scored Releases in the cohort and a competition rank
/// no greater than `floor(N / 100)`.
#[must_use]
pub fn qualifies_for_top_percent(rank: u32, cohort_size: u32) -> bool {
    cohort_size >= 100 && rank <= cohort_size / 100
}

/// A minimal 256-bit unsigned integer used only for exact scoring arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct U256([u64; 4]);

#[allow(clippy::cast_possible_truncation, clippy::needless_range_loop)]
impl U256 {
    const ZERO: Self = Self([0, 0, 0, 0]);

    fn from_u64(value: u64) -> Self {
        Self([value, 0, 0, 0])
    }

    fn from_u128(value: u128) -> Self {
        Self([value as u64, (value >> 64) as u64, 0, 0])
    }

    fn is_zero(self) -> bool {
        self.0 == [0, 0, 0, 0]
    }

    fn to_u64(self) -> Option<u64> {
        if self.0[1] == 0 && self.0[2] == 0 && self.0[3] == 0 {
            Some(self.0[0])
        } else {
            None
        }
    }

    fn add(self, other: Self) -> Self {
        let mut result = [0_u64; 4];
        let mut carry = 0_u128;
        for (index, output) in result.iter_mut().enumerate() {
            let sum = u128::from(self.0[index]) + u128::from(other.0[index]) + carry;
            *output = sum as u64;
            carry = sum >> 64;
        }
        debug_assert_eq!(carry, 0, "U256 addition overflow");
        Self(result)
    }

    fn sub(self, other: Self) -> Self {
        let mut result = [0_u64; 4];
        let mut borrow = 0_u128;
        for (index, output) in result.iter_mut().enumerate() {
            let left = u128::from(self.0[index]);
            let right = u128::from(other.0[index]) + borrow;
            if left >= right {
                *output = (left - right) as u64;
                borrow = 0;
            } else {
                *output = ((1_u128 << 64) + left - right) as u64;
                borrow = 1;
            }
        }
        debug_assert_eq!(borrow, 0, "U256 subtraction underflow");
        Self(result)
    }

    fn mul_small(self, factor: u64) -> Self {
        let mut result = [0_u64; 4];
        let mut carry = 0_u128;
        for (index, output) in result.iter_mut().enumerate() {
            let product = u128::from(self.0[index]) * u128::from(factor) + carry;
            *output = product as u64;
            carry = product >> 64;
        }
        debug_assert_eq!(carry, 0, "U256 multiplication overflow");
        Self(result)
    }

    fn mul_pow10(self, exponent: u32) -> Self {
        (0..exponent).fold(self, |value, _| value.mul_small(10))
    }

    fn div_small(self, divisor: u64) -> (Self, u64) {
        debug_assert!(divisor != 0, "U256 division by zero");
        let divisor = u128::from(divisor);
        let mut result = [0_u64; 4];
        let mut remainder = 0_u128;
        for index in (0..4).rev() {
            let current = (remainder << 64) | u128::from(self.0[index]);
            result[index] = (current / divisor) as u64;
            remainder = current % divisor;
        }
        (Self(result), remainder as u64)
    }

    fn shr(self, bits: u32) -> Self {
        if bits >= 256 {
            return Self::ZERO;
        }
        let words = (bits / 64) as usize;
        let shift = bits % 64;
        let mut result = [0_u64; 4];
        for index in 0..4 {
            let source = index + words;
            if source >= 4 {
                break;
            }
            let mut value = self.0[source] >> shift;
            if shift != 0 && source + 1 < 4 {
                value |= self.0[source + 1] << (64 - shift);
            }
            result[index] = value;
        }
        Self(result)
    }

    fn shl(self, bits: u32) -> Self {
        if bits >= 256 {
            return Self::ZERO;
        }
        let words = (bits / 64) as usize;
        let shift = bits % 64;
        let mut result = [0_u64; 4];
        for index in (0..4).rev() {
            if index < words {
                break;
            }
            let source = index - words;
            let mut value = self.0[source] << shift;
            if shift != 0 && source > 0 {
                value |= self.0[source - 1] >> (64 - shift);
            }
            result[index] = value;
        }
        Self(result)
    }

    /// Floor integer square root using the restoring binary algorithm.
    fn isqrt(mut self) -> Self {
        let mut result = Self::ZERO;
        let mut bit = Self::from_u64(1).shl(254);
        while self < bit {
            bit = bit.shr(2);
        }
        while !bit.is_zero() {
            let candidate = result.add(bit);
            if self >= candidate {
                self = self.sub(candidate);
                result = result.shr(1).add(bit);
            } else {
                result = result.shr(1);
            }
            bit = bit.shr(2);
        }
        result
    }
}

impl PartialOrd for U256 {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for U256 {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        for index in (0..4).rev() {
            match self.0[index].cmp(&other.0[index]) {
                core::cmp::Ordering::Equal => {}
                ordering => return ordering,
            }
        }
        core::cmp::Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weight(value: &str) -> Weight {
        Weight::parse(value).expect("valid weight")
    }

    #[test]
    fn weights_parse_without_floating_point() {
        assert_eq!(weight("1").scaled(), 10_000);
        assert_eq!(weight("10").scaled(), 100_000);
        assert_eq!(weight("0.0001").scaled(), 1);
        assert_eq!(weight("2.3456").scaled(), 23_456);
        assert!(matches!(
            Weight::parse("-1"),
            Err(AcclaimError::WeightSyntax)
        ));
        assert!(matches!(
            Weight::parse("1.00001"),
            Err(AcclaimError::WeightSyntax)
        ));
        assert!(matches!(
            Weight::parse("10.0001"),
            Err(AcclaimError::WeightOutOfRange)
        ));
    }

    #[test]
    fn formula_matches_the_published_examples() {
        let one = Weight::ONE;
        assert_eq!(
            contribution_micros(one, one, Some(1), true).expect("score"),
            100_000_000
        );
        assert_eq!(
            contribution_micros(one, one, Some(2), true).expect("score"),
            73_639_610
        );
        assert_eq!(
            contribution_micros(one, one, Some(3), true).expect("score"),
            61_961_524
        );
        assert_eq!(
            contribution_micros(one, one, Some(4), true).expect("score"),
            55_000_000
        );
        assert_eq!(
            contribution_micros(one, one, Some(9), true).expect("score"),
            40_000_000
        );
        assert_eq!(
            contribution_micros(one, one, Some(10), true).expect("score"),
            38_460_499
        );
        assert_eq!(
            contribution_micros(one, one, None, true).expect("score"),
            10_000_000
        );
        assert_eq!(
            contribution_micros(one, one, Some(1), false).expect("score"),
            0
        );
        assert_eq!(
            contribution_micros(Weight::ZERO, one, Some(1), true).expect("score"),
            0
        );
        assert_eq!(
            contribution_micros(Weight::MAX, Weight::MAX, Some(1), true).expect("score"),
            10_000_000_000
        );
    }

    #[test]
    fn expected_totals_match_the_oracle_shape() {
        let one = Weight::ONE;
        let contribution =
            |rank: Option<u32>| contribution_micros(one, one, rank, true).expect("score");
        assert_eq!(3 * contribution(Some(1)), 300_000_000);
        assert_eq!(
            2 * contribution(Some(2)) + contribution(Some(3)),
            209_240_744
        );
        assert_eq!(contribution(Some(4)) + contribution(Some(2)), 128_639_610);
        assert_eq!(2 * contribution(Some(3)), 123_923_048);
        assert_eq!(contribution(Some(7)) + contribution(Some(4)), 99_016_803);
        assert_eq!(contribution(Some(5)), 50_249_224);
        assert_eq!(contribution(Some(6)), 46_742_346);
        assert_eq!(contribution(Some(8)), 41_819_805);
        assert_eq!(contribution(Some(9)), 40_000_000);
        assert_eq!(contribution(Some(10)), 38_460_499);
    }

    #[test]
    fn displays_six_and_two_decimals_half_up() {
        assert_eq!(format_micros(300_000_000), "300.000000");
        assert_eq!(format_micros(209_240_744), "209.240744");
        assert_eq!(format_two_decimals(300_000_000), "300.00");
        assert_eq!(format_two_decimals(209_240_744), "209.24");
        assert_eq!(format_two_decimals(128_639_610), "128.64");
    }

    #[test]
    fn competition_ranking_preserves_ties_and_stable_order() {
        let id = |value| Uuid::from_u128(value);
        let ranked = competition_ranks(vec![
            RankInput {
                reference_id: id(4),
                score_micros: 50,
                curation_count: 1,
                best_rank: Some(1),
            },
            RankInput {
                reference_id: id(3),
                score_micros: 100,
                curation_count: 2,
                best_rank: Some(2),
            },
            RankInput {
                reference_id: id(2),
                score_micros: 100,
                curation_count: 2,
                best_rank: Some(2),
            },
            RankInput {
                reference_id: id(1),
                score_micros: 75,
                curation_count: 1,
                best_rank: None,
            },
        ]);
        assert_eq!(
            ranked.iter().map(|row| row.rank).collect::<Vec<_>>(),
            vec![1, 1, 3, 4]
        );
        assert_eq!(ranked[0].reference_id, id(2));
        assert_eq!(ranked[1].reference_id, id(3));
    }

    #[test]
    fn top_percent_requires_a_meaningful_cohort() {
        assert!(!qualifies_for_top_percent(1, 99));
        assert!(qualifies_for_top_percent(1, 100));
        assert!(!qualifies_for_top_percent(2, 100));
    }
}
