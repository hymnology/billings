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

/// Why a spelled transposition has no legal result.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TransposeError {
    /// The target letter needs more than two sharps or flats. Carries the
    /// letter and the alteration it would need.
    AlterOutOfRange {
        /// The letter the interval lands on.
        step: Step,
        /// The alteration that letter would need (outside −2..=2).
        alter: i32,
    },
    /// The target octave does not fit an `i8`. Carries the octave it would need.
    OctaveOutOfRange {
        /// The octave the interval lands in.
        octave: i32,
    },
}

impl core::fmt::Display for TransposeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            TransposeError::AlterOutOfRange { step, alter } => write!(
                f,
                "transposition needs {step:?} with alteration {alter}; only -2..=2 can be spelled"
            ),
            TransposeError::OctaveOutOfRange { octave } => {
                write!(
                    f,
                    "transposition lands in octave {octave}, outside -128..=127"
                )
            }
        }
    }
}

impl core::error::Error for TransposeError {}

impl PitchClass {
    /// Transpose by a spelled interval, preserving letter spelling, discarding
    /// the octave. Used to move an arrangement's key alongside its voices.
    ///
    /// # Errors
    ///
    /// [`TransposeError::AlterOutOfRange`] when the target letter would need
    /// more than two sharps or flats.
    pub fn transpose(&self, by: Interval) -> Result<PitchClass, TransposeError> {
        let moved = Pitch {
            step: self.step,
            alter: self.alter,
            octave: 0,
        }
        .transpose(by)?;
        Ok(PitchClass {
            step: moved.step,
            alter: moved.alter,
        })
    }
}

impl Pitch {
    /// The most sharps (or, negated, flats) a spelled pitch may carry.
    pub const MAX_ALTER: i8 = 2;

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
    /// The kernel never respells to dodge a bad result: when the target
    /// letter would need more than [`Pitch::MAX_ALTER`] sharps or flats, it
    /// refuses. All arithmetic is in `i32`, so no `i8` interval can overflow.
    ///
    /// # Errors
    ///
    /// - [`TransposeError::OctaveOutOfRange`] when the octave does not fit an `i8`.
    /// - [`TransposeError::AlterOutOfRange`] when the alteration is outside −2..=2.
    pub fn transpose(&self, by: Interval) -> Result<Pitch, TransposeError> {
        let raw_index = i32::from(self.step.index()) + i32::from(by.generic);
        // `rem_euclid(7)` is in `0..=6`, so the conversion cannot fail.
        let step = Step::from_index(i8::try_from(raw_index.rem_euclid(7)).unwrap_or(0));
        let octave_wide = i32::from(self.octave) + raw_index.div_euclid(7);
        let octave = i8::try_from(octave_wide).map_err(|_| TransposeError::OctaveOutOfRange {
            octave: octave_wide,
        })?;
        let target_abs = self.abs_semitone() + i32::from(by.chroma);
        let natural = i32::from(octave) * 12 + i32::from(step.natural_semitone());
        let alter_wide = target_abs - natural;
        let max = i32::from(Self::MAX_ALTER);
        if !(-max..=max).contains(&alter_wide) {
            return Err(TransposeError::AlterOutOfRange {
                step,
                alter: alter_wide,
            });
        }
        // In −2..=2, so the conversion cannot fail.
        let alter = i8::try_from(alter_wide).unwrap_or(0);
        Ok(Pitch {
            step,
            alter,
            octave,
        })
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
        assert_eq!(out, Ok(Fixture::p(Step::F, 0, 4)));
    }

    #[test]
    fn transpose_preserves_spelling_gs_to_ab_case() {
        // G#4 + diminished second (1 step, 0 semitones) = A♭4, NOT A♮4.
        let out = Fixture::p(Step::G, 1, 4).transpose(Interval {
            generic: 1,
            chroma: 0,
        });
        assert_eq!(out, Ok(Fixture::p(Step::A, -1, 4)));
    }

    #[test]
    fn octave_carry() {
        // B4 + minor second (1 step, 1 semitone) = C5.
        let out = Fixture::p(Step::B, 0, 4).transpose(Interval {
            generic: 1,
            chroma: 1,
        });
        assert_eq!(out, Ok(Fixture::p(Step::C, 0, 5)));
    }

    #[test]
    fn octave_carry_downward() {
        // C4 - minor second (generic -1, chroma -1) = B3.
        let out = Fixture::p(Step::C, 0, 4).transpose(Interval {
            generic: -1,
            chroma: -1,
        });
        assert_eq!(out, Ok(Fixture::p(Step::B, 0, 3)));
    }

    #[test]
    fn tune_pitch_pitch_transpose_allows_double_sharp() {
        // F♯4 up an augmented unison (0 steps, +1 semitone) = F𝄪4.
        let out = Fixture::p(Step::F, 1, 4).transpose(Interval {
            generic: 0,
            chroma: 1,
        });
        assert_eq!(out, Ok(Fixture::p(Step::F, 2, 4)));
    }

    #[test]
    fn tune_pitch_pitch_transpose_rejects_triple_sharp() {
        // F𝄪4 up an augmented unison would be F♯♯♯4.
        let out = Fixture::p(Step::F, 2, 4).transpose(Interval {
            generic: 0,
            chroma: 1,
        });
        assert_eq!(
            out,
            Err(TransposeError::AlterOutOfRange {
                step: Step::F,
                alter: 3
            })
        );
    }

    #[test]
    fn tune_pitch_pitch_transpose_rejects_triple_flat() {
        // B𝄫4 down an augmented unison would be B♭♭♭4.
        let out = Fixture::p(Step::B, -2, 4).transpose(Interval {
            generic: 0,
            chroma: -1,
        });
        assert_eq!(
            out,
            Err(TransposeError::AlterOutOfRange {
                step: Step::B,
                alter: -3
            })
        );
    }

    #[test]
    fn tune_pitch_pitch_transpose_extreme_generic_is_an_error_not_a_panic() {
        // B (index 6) + generic 127 overflowed `i8` addition and panicked.
        // C23 natural is far above B4 + 0 semitones: no legal alteration.
        let up = Fixture::p(Step::B, 0, 4).transpose(Interval {
            generic: i8::MAX,
            chroma: 0,
        });
        assert!(matches!(up, Err(TransposeError::AlterOutOfRange { .. })));
        let down = Fixture::p(Step::C, 0, 4).transpose(Interval {
            generic: i8::MIN,
            chroma: 0,
        });
        assert!(matches!(down, Err(TransposeError::AlterOutOfRange { .. })));
    }

    #[test]
    fn tune_pitch_pitch_transpose_rejects_octave_beyond_i8() {
        // Octave 127 + 127 steps (18 octaves + 1 step) = octave 145: not an `i8`.
        let out = Fixture::p(Step::C, 0, i8::MAX).transpose(Interval {
            generic: i8::MAX,
            chroma: 0,
        });
        assert_eq!(out, Err(TransposeError::OctaveOutOfRange { octave: 145 }));
    }

    #[test]
    fn tune_pitch_pitch_class_transpose_rejects_triple_flat() {
        // B𝄫 down an augmented unison: the key path refuses too.
        let pc = PitchClass {
            step: Step::B,
            alter: -2,
        };
        let out = pc.transpose(Interval {
            generic: 0,
            chroma: -1,
        });
        assert!(matches!(
            out,
            Err(TransposeError::AlterOutOfRange { alter: -3, .. })
        ));
    }

    #[test]
    fn tune_pitch_transpose_error_displays_the_bad_spelling() {
        let e = TransposeError::AlterOutOfRange {
            step: Step::F,
            alter: 3,
        };
        assert_eq!(
            e.to_string(),
            "transposition needs F with alteration 3; only -2..=2 can be spelled"
        );
    }
}
