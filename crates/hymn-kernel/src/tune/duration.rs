//! Exact rational note durations (no floats), time signatures, and keys.

use core::cmp::Ordering;

use super::pitch::PitchClass;

/// An exact rational note duration, in whole-note units (`1/4` = quarter).
/// Always stored reduced with a non-zero denominator.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Dur {
    num: u32,
    den: u32,
}

impl Dur {
    /// Construct a reduced duration; `None` if `den == 0`.
    pub fn new(num: u32, den: u32) -> Option<Dur> {
        if den == 0 {
            return None;
        }
        if num == 0 {
            return Some(Dur { num: 0, den: 1 });
        }
        let g = Dur::gcd128(u128::from(num), u128::from(den)).max(1);
        // Dividing by a common factor only shrinks, so both still fit.
        Some(Dur {
            num: u32::try_from(u128::from(num) / g).ok()?,
            den: u32::try_from(u128::from(den) / g).ok()?,
        })
    }

    /// The zero duration, `0/1` — the additive identity, useful as a sum seed.
    pub fn zero() -> Dur {
        Dur { num: 0, den: 1 }
    }

    /// A whole note, `1/1`.
    pub fn whole() -> Dur {
        Dur { num: 1, den: 1 }
    }

    /// A quarter note, `1/4`.
    pub fn quarter() -> Dur {
        Dur { num: 1, den: 4 }
    }

    /// The reduced numerator.
    pub fn num(&self) -> u32 {
        self.num
    }

    /// The reduced denominator (≥ 1).
    pub fn den(&self) -> u32 {
        self.den
    }

    /// The exact sum, or `None` when its reduced numerator or denominator does
    /// not fit in a `u32` (e.g. `1/p + 1/q` for two large primes). There is no
    /// `+` operator: a sum that cannot be held is never clamped or wrapped.
    pub fn checked_add(self, rhs: Dur) -> Option<Dur> {
        // a/b + c/d = (a*d + c*b) / (b*d), then reduce. Each product is below
        // 2^64, so the u128 sum cannot overflow.
        let num =
            u128::from(self.num) * u128::from(rhs.den) + u128::from(rhs.num) * u128::from(self.den);
        let den = u128::from(self.den) * u128::from(rhs.den);
        let g = Dur::gcd128(num, den).max(1);
        Some(Dur {
            num: u32::try_from(num / g).ok()?,
            den: u32::try_from(den / g).ok()?,
        })
    }
}

impl PartialOrd for Dur {
    fn partial_cmp(&self, other: &Dur) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Dur {
    fn cmp(&self, other: &Dur) -> Ordering {
        // a/b vs c/d  ->  a*d vs c*b (den > 0, so direction preserved).
        (u64::from(self.num) * u64::from(other.den))
            .cmp(&(u64::from(other.num) * u64::from(self.den)))
    }
}

/// A simple time signature, e.g. 4/4 or 6/8.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimeSig {
    /// Beats per bar (numerator).
    pub beats: u8,
    /// Beat unit as a note-value denominator (4 = quarter).
    pub unit: u8,
}

impl TimeSig {
    /// The length of one full bar, or `None` when the beat unit is zero.
    pub fn bar(&self) -> Option<Dur> {
        Dur::new(u32::from(self.beats), u32::from(self.unit))
    }
}

/// Major or minor mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    /// Major.
    Major,
    /// Minor.
    Minor,
}

/// A key: a tonic pitch class plus a mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    /// The tonic (letter + alteration).
    pub tonic: PitchClass,
    /// Major or minor.
    pub mode: Mode,
}

impl Dur {
    fn gcd128(mut a: u128, mut b: u128) -> u128 {
        while b != 0 {
            let t = b;
            b = a % b;
            a = t;
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotted_quarter_is_3_8() {
        // quarter + eighth = 3/8, exactly.
        let dotted = Dur::new(1, 4)
            .unwrap()
            .checked_add(Dur::new(1, 8).unwrap())
            .unwrap();
        assert_eq!((dotted.num(), dotted.den()), (3, 8));
    }

    #[test]
    fn dur_reduces_on_construction() {
        let d = Dur::new(2, 8).unwrap();
        assert_eq!((d.num(), d.den()), (1, 4));
    }

    #[test]
    fn dur_sum_exact_no_floats() {
        // four quarters sum to exactly one whole.
        let q = Dur::new(1, 4).unwrap();
        let sum = [q, q, q].iter().try_fold(q, |acc, d| acc.checked_add(*d));
        assert_eq!(sum, Some(Dur::whole()));
    }

    #[test]
    fn tune_duration_dur_checked_add_survives_a_cross_product_past_u64() {
        // a*d + c*b = 2 * (2^32 - 1)^2 > u64::MAX, but the reduced sum,
        // u32::MAX / ((u32::MAX - 1) / 2), fits.
        let big = Dur::new(u32::MAX, u32::MAX - 1).unwrap();
        let sum = big.checked_add(big).unwrap();
        assert_eq!((sum.num(), sum.den()), (u32::MAX, (u32::MAX - 1) / 2));
    }

    #[test]
    fn tune_duration_dur_checked_add_is_none_when_the_sum_does_not_fit() {
        // Two large primes: the reduced denominator is their product.
        let a = Dur::new(1, 4_294_967_291).unwrap();
        let b = Dur::new(1, 4_294_967_279).unwrap();
        assert_eq!(a.checked_add(b), None);
    }

    #[test]
    fn dur_rejects_zero_denominator() {
        assert_eq!(Dur::new(1, 0), None);
    }

    #[test]
    fn tune_duration_time_sig_bar_is_beats_over_unit() {
        let bar = |beats, unit| TimeSig { beats, unit }.bar();
        assert_eq!(bar(2, 2), Some(Dur::whole()));
        assert_eq!(bar(6, 8), Dur::new(3, 4));
        assert_eq!(bar(4, 0), None);
    }

    #[test]
    fn dur_orders_by_value() {
        assert!(Dur::new(1, 8).unwrap() < Dur::new(1, 4).unwrap());
    }
}
