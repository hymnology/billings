//! Exact rational note durations (no floats), time signatures, and keys.

use core::cmp::Ordering;
use core::ops::Add;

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
        let g = Dur::gcd64(u64::from(num), u64::from(den)).max(1);
        Some(Dur {
            num: u32::try_from(u64::from(num) / g).unwrap_or(num),
            den: u32::try_from(u64::from(den) / g).unwrap_or(den),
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
}

impl Add for Dur {
    type Output = Dur;
    fn add(self, rhs: Dur) -> Dur {
        // a/b + c/d = (a*d + c*b) / (b*d), then reduce. u64 intermediates avoid
        // overflow for any realistic hymn duration.
        let num =
            u64::from(self.num) * u64::from(rhs.den) + u64::from(rhs.num) * u64::from(self.den);
        let den = u64::from(self.den) * u64::from(rhs.den);
        let g = Dur::gcd64(num, den).max(1);
        Dur {
            num: u32::try_from(num / g).unwrap_or(u32::MAX),
            den: u32::try_from(den / g).unwrap_or(1),
        }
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
    fn gcd64(mut a: u64, mut b: u64) -> u64 {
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
        let dotted = Dur::new(1, 4).unwrap() + Dur::new(1, 8).unwrap();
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
        let sum = q + q + q + q;
        assert_eq!(sum, Dur::whole());
    }

    #[test]
    fn dur_rejects_zero_denominator() {
        assert_eq!(Dur::new(1, 0), None);
    }

    #[test]
    fn dur_orders_by_value() {
        assert!(Dur::new(1, 8).unwrap() < Dur::new(1, 4).unwrap());
    }
}
