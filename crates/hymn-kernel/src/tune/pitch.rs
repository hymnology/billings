//! Spelled pitches and intervals. Transposition preserves spelling by working
//! on (letter, alteration, octave), never on semitones alone.

/// A diatonic letter step.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step {
    /// C.
    C,
    /// D.
    D,
    /// E.
    E,
    /// F.
    F,
    /// G.
    G,
    /// A.
    A,
    /// B.
    B,
}

impl Step {
    /// Diatonic index, C=0 … B=6.
    pub fn index(self) -> i8 {
        match self {
            Step::C => 0,
            Step::D => 1,
            Step::E => 2,
            Step::F => 3,
            Step::G => 4,
            Step::A => 5,
            Step::B => 6,
        }
    }

    /// The letter for a diatonic index, reduced into `0..=6` (Euclidean).
    pub fn from_index(i: i8) -> Step {
        match i.rem_euclid(7) {
            0 => Step::C,
            1 => Step::D,
            2 => Step::E,
            3 => Step::F,
            4 => Step::G,
            5 => Step::A,
            _ => Step::B,
        }
    }

    /// Semitones above C for the natural of this letter.
    pub fn natural_semitone(self) -> i8 {
        match self {
            Step::C => 0,
            Step::D => 2,
            Step::E => 4,
            Step::F => 5,
            Step::G => 7,
            Step::A => 9,
            Step::B => 11,
        }
    }
}

/// A spelled pitch: letter + alteration (−2..=2) + octave (C4 = middle C).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Pitch {
    /// Letter name.
    pub step: Step,
    /// Chromatic alteration in semitones: −1 = flat, +1 = sharp, etc.
    pub alter: i8,
    /// Octave number (scientific pitch notation; C4 is middle C).
    pub octave: i8,
}

/// A spelled interval: generic size (0-based diatonic steps) + chromatic size.
///
/// A minor third up is `{ generic: 2, chroma: 3 }`; downward intervals use
/// negative values in both fields.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Interval {
    /// Diatonic step count (0 = unison, 2 = a third, …). Signed for direction.
    pub generic: i8,
    /// Chromatic size in semitones. Signed for direction.
    pub chroma: i8,
}

/// A pitch without an octave: letter + alteration. Used by keys.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PitchClass {
    /// Letter name.
    pub step: Step,
    /// Chromatic alteration in semitones.
    pub alter: i8,
}

impl PitchClass {
    /// Transpose by a spelled interval, preserving letter spelling, discarding
    /// the octave. Used to move an arrangement's key alongside its voices.
    pub fn transpose(&self, by: Interval) -> PitchClass {
        let moved = Pitch {
            step: self.step,
            alter: self.alter,
            octave: 0,
        }
        .transpose(by);
        PitchClass {
            step: moved.step,
            alter: moved.alter,
        }
    }
}

impl Pitch {
    /// Clamp an `i32` into `i8`, saturating at the bounds.
    fn saturate(v: i32) -> i8 {
        i8::try_from(v).unwrap_or(if v < 0 { i8::MIN } else { i8::MAX })
    }

    /// Absolute semitone from C0, spelling included.
    pub fn abs_semitone(&self) -> i32 {
        i32::from(self.octave) * 12
            + i32::from(self.step.natural_semitone())
            + i32::from(self.alter)
    }

    /// Transpose by a spelled interval, preserving letter spelling.
    ///
    /// The new letter is chosen by the generic (diatonic) size, then the
    /// alteration is set to whatever lands the absolute semitone on
    /// `old + chroma`. So `G♯` up a diminished second spells `A♭`, never `A♮`.
    ///
    /// The function is total. The step sum is computed in `i16`, so no `i8`
    /// interval can overflow it. An octave or alteration beyond `i8` (only
    /// absurd intervals reach one) saturates at the `i8` bound; it never wraps
    /// and never falls back to a natural.
    pub fn transpose(&self, by: Interval) -> Pitch {
        let raw_index = i16::from(self.step.index()) + i16::from(by.generic);
        // `rem_euclid(7)` is in `0..=6`, so the conversion cannot fail.
        let step = Step::from_index(i8::try_from(raw_index.rem_euclid(7)).unwrap_or(0));
        let octave = Self::saturate(i32::from(self.octave) + i32::from(raw_index.div_euclid(7)));
        let target_abs = self.abs_semitone() + i32::from(by.chroma);
        let natural = i32::from(octave) * 12 + i32::from(step.natural_semitone());
        let alter = Self::saturate(target_abs - natural);
        Pitch {
            step,
            alter,
            octave,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn p(step: Step, alter: i8, octave: i8) -> Pitch {
            Pitch {
                step,
                alter,
                octave,
            }
        }
    }

    #[test]
    fn m3_up_from_d_is_f() {
        // D4 + minor third (2 diatonic steps, 3 semitones) = F4 natural.
        let out = Fixture::p(Step::D, 0, 4).transpose(Interval {
            generic: 2,
            chroma: 3,
        });
        assert_eq!(out, Fixture::p(Step::F, 0, 4));
    }

    #[test]
    fn transpose_preserves_spelling_gs_to_ab_case() {
        // G#4 + diminished second (1 step, 0 semitones) = A♭4, NOT A♮4.
        let out = Fixture::p(Step::G, 1, 4).transpose(Interval {
            generic: 1,
            chroma: 0,
        });
        assert_eq!(out, Fixture::p(Step::A, -1, 4));
    }

    #[test]
    fn octave_carry() {
        // B4 + minor second (1 step, 1 semitone) = C5.
        let out = Fixture::p(Step::B, 0, 4).transpose(Interval {
            generic: 1,
            chroma: 1,
        });
        assert_eq!(out, Fixture::p(Step::C, 0, 5));
    }

    #[test]
    fn transpose_by_extreme_generic_does_not_overflow() {
        // B (index 6) + generic 127 overflowed `i8` addition and panicked.
        let up = Fixture::p(Step::B, 0, 4).transpose(Interval {
            generic: i8::MAX,
            chroma: 0,
        });
        // 6 + 127 = 133 steps = 19 octaves + C.
        assert_eq!((up.step, up.octave), (Step::C, 23));
        let down = Fixture::p(Step::C, 0, 4).transpose(Interval {
            generic: i8::MIN,
            chroma: 0,
        });
        // 0 - 128 = 19 octaves down (−133) + 5 steps = A.
        assert_eq!((down.step, down.octave), (Step::A, -15));
    }

    #[test]
    fn transpose_out_of_range_alteration_saturates_not_natural() {
        // C23 natural is 217 semitones above the target B4, which no `i8`
        // alteration can reach. It must saturate, never claim a natural.
        let out = Fixture::p(Step::B, 0, 4).transpose(Interval {
            generic: i8::MAX,
            chroma: 0,
        });
        assert_eq!(out.alter, i8::MIN);
    }

    #[test]
    fn octave_carry_downward() {
        // C4 - minor second (generic -1, chroma -1) = B3.
        let out = Fixture::p(Step::C, 0, 4).transpose(Interval {
            generic: -1,
            chroma: -1,
        });
        assert_eq!(out, Fixture::p(Step::B, 0, 3));
    }
}
