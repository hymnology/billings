//! # `import` — the MusicXML seam (EPIC-07, `feature = "import-musicxml"`)
//!
//! Optical music recognition (OMR) turns a scanned page into MusicXML. This
//! module turns that MusicXML *string* into kernel values. The rules match the
//! [`codec`](crate::codec) seam:
//!
//! - functions take `&str` — never a path;
//! - the XML crate's error type never crosses the public API — the opaque
//!   [`ImportError`] owns the seam;
//! - `default = []` survives — this whole module is behind `import-musicxml`.
//!
//! Recognition is imperfect, so a doubt is *data*, not a failure: everything
//! the mapper had to assume, repair or leave out is listed in
//! [`ImportedSetting::notes`]. An [`ImportError`] means there was no music to
//! return at all.

mod musicxml;
mod rhythm;

pub use musicxml::{MissingClef, MusicXml};

use core::fmt;

use crate::tune::duration::{Dur, Key, TimeSig};
use crate::tune::melody::Melody;
use crate::tune::pitch::Pitch;
use crate::tune::{PrintedSystem, Voicing};

/// What one recognized score holds. It is a *candidate*: it has no name, no
/// credits and no rights, and a person must review it before it becomes a
/// [`Tune`](crate::tune::Tune) or an [`Arrangement`](crate::tune::Arrangement).
///
/// MusicXML does not mark where a line of the hymn ends. So the melody, and
/// every voice, is always **one single phrase**; the reviewer splits it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ImportedSetting {
    /// The top line of the score.
    pub melody: Melody,
    /// All the lines, when there are two to four of them. Every voice has the
    /// same total duration. `None` for a lone melody, or when the lines cannot
    /// be named (see [`ImportIssue::VoicingUnclear`]).
    pub voicing: Option<Voicing>,
    /// The first key signature. `None` when no readable one was found.
    pub key: Option<Key>,
    /// The first time signature. `None` when no readable one was found.
    pub time: Option<TimeSig>,
    /// The upbeat, when the first measure is shorter than a full bar.
    pub pickup: Option<Dur>,
    /// The printed lines of the source, in order. Their measures are all the
    /// measures of the music.
    pub systems: Vec<PrintedSystem>,
    /// Everything the mapper assumed, repaired or left out, in measure order.
    /// Notes about the whole piece come first.
    pub notes: Vec<ImportNote>,
}

/// One thing for the reviewer to check.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImportNote {
    /// Which measure, counted from 1 at the start of the file. An upbeat counts
    /// as measure 1, so this can differ from the printed bar number. `None`
    /// when the note is about the whole piece.
    pub measure: Option<usize>,
    /// What to check.
    pub issue: ImportIssue,
}

/// What a reviewer should check. Lines are counted from 1 at the top of the
/// score; staves likewise, across all parts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum ImportIssue {
    /// The key signature does not say major or minor; major was assumed.
    ModeAssumed,
    /// A key signature could not be read and was skipped.
    KeyUnreadable,
    /// A later or parallel key signature differs from the first, which is kept.
    KeyConflict,
    /// The key signature that starts here on one staff is missing or has too few
    /// signs. The notes have the sharps and flats of the hymn's key.
    KeyAssumed {
        /// The staff.
        staff: usize,
    },
    /// A time signature could not be read and was skipped.
    TimeUnreadable,
    /// A later or parallel time signature differs from the first, which is kept.
    TimeConflict {
        /// The other time signature.
        found: TimeSig,
    },
    /// The first measure is short but not marked as an upbeat; it was taken as
    /// one. A note may be missing instead.
    PickupAssumed,
    /// The printed line that starts here has a staff with no readable clef, or
    /// with one that a hymn does not use there. The notes are named after the
    /// clef that this staff most likely has.
    ClefAssumed {
        /// The staff.
        staff: usize,
        /// Bass clef; otherwise treble clef.
        bass: bool,
    },
    /// A clef is missing on a staff that this file does not hold, so nothing was
    /// corrected.
    ClefUnplaced {
        /// The page, counted from 1.
        page: u32,
        /// The staff on that page, counted from 1 at the top.
        staff: usize,
    },
    /// The page has another number of staves than the first page with music, so
    /// it is not known which voice goes on where. Its music was left out.
    PageLeftOut {
        /// The page, counted from 1.
        page: u32,
    },
    /// The hymn has an accompaniment beside the voices. A setting holds only
    /// voices, so it was left out.
    AccompanimentLeftOut,
    /// Nobody sings in this printed line: a prelude or an interlude, or the
    /// singers' staves were not found. It was left out.
    UnsungLineLeftOut {
        /// The page, counted from 1.
        page: u32,
        /// Its place among the lines of the page, counted from 1.
        line: usize,
    },
    /// The measure does not fill its bar, or overfills it.
    MeasureLength {
        /// The length of a full bar.
        expected: Dur,
        /// The length of this measure.
        found: Dur,
    },
    /// A staff with two lines showed one single note here; both lines sing it.
    UnisonAssumed {
        /// The staff.
        staff: usize,
    },
    /// Notes of the measure had lengths that did not fit together. Dots were
    /// added or taken away, or lengths halved or doubled, until they did.
    LengthsAssumed,
    /// A line had no music for part of the measure; a rest fills the hole.
    GapFilled {
        /// The line.
        line: usize,
    },
    /// This note fits none of the lines and was left out.
    NoteDropped {
        /// The note that was left out.
        pitch: Pitch,
    },
    /// A note without a usable pitch or duration was left out.
    NoteUnreadable,
    /// A grace note or cue note was left out; the kernel does not model them.
    SmallNoteDropped,
    /// A tie did not lead to a second note of the same pitch; it was removed.
    /// It may be a slur.
    TieDropped {
        /// The line.
        line: usize,
    },
    /// A slur had no matching other end; it was removed.
    SlurDropped {
        /// The line.
        line: usize,
    },
    /// A repeat sign or numbered ending was left out; the kernel does not model
    /// them. The music is written once.
    RepeatIgnored,
    /// The part is for a transposing instrument. Pitches are as written.
    TransposingPart,
    /// The score carries words under the notes. They were not read.
    LyricsIgnored,
    /// There are two or three lines, so the voice names are a guess.
    VoiceNamesGuessed,
    /// There are more than four lines, so only the melody is returned.
    VoicingUnclear {
        /// How many lines there are.
        lines: usize,
    },
}

impl fmt::Display for ImportNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(measure) = self.measure {
            write!(f, "measure {measure}: ")?;
        }
        match self.issue {
            ImportIssue::ModeAssumed => f.write_str("major assumed; the key may be minor"),
            ImportIssue::KeyUnreadable => f.write_str("key signature not readable"),
            ImportIssue::KeyConflict => f.write_str("different key signature; first one kept"),
            ImportIssue::KeyAssumed { staff } => write!(
                f,
                "key signature of staff {staff} not clear; the hymn's key used"
            ),
            ImportIssue::TimeUnreadable => f.write_str("time signature not readable"),
            ImportIssue::TimeConflict { found } => write!(
                f,
                "different time signature {}/{}; first one kept",
                found.beats, found.unit
            ),
            ImportIssue::PickupAssumed => {
                f.write_str("short first measure taken as an upbeat; a note may be missing")
            }
            ImportIssue::ClefAssumed { staff, bass } => write!(
                f,
                "clef of staff {staff} not clear; {} clef assumed for this line",
                if bass { "bass" } else { "treble" }
            ),
            ImportIssue::ClefUnplaced { page, staff } => {
                write!(f, "no clef on page {page}, staff {staff}; not corrected")
            }
            ImportIssue::PageLeftOut { page } => write!(
                f,
                "the music of page {page} has another number of staves; left out"
            ),
            ImportIssue::AccompanimentLeftOut => f.write_str("the accompaniment was left out"),
            ImportIssue::UnsungLineLeftOut { page, line } => {
                write!(f, "page {page}, line {line} has no singers; left out")
            }
            ImportIssue::MeasureLength { expected, found } => write!(
                f,
                "measure lasts {}/{}, but a bar is {}/{}",
                found.num(),
                found.den(),
                expected.num(),
                expected.den()
            ),
            ImportIssue::UnisonAssumed { staff } => {
                write!(f, "one note on staff {staff} given to both lines")
            }
            ImportIssue::LengthsAssumed => {
                f.write_str("note lengths did not fit the bar; the likely ones used")
            }
            ImportIssue::GapFilled { line } => write!(f, "hole in line {line} filled with a rest"),
            ImportIssue::NoteDropped { pitch } => write!(
                f,
                "extra note {:?}{}{} left out",
                pitch.step,
                match pitch.alter {
                    -2 => "bb",
                    -1 => "b",
                    1 => "#",
                    2 => "##",
                    _ => "",
                },
                pitch.octave
            ),
            ImportIssue::NoteUnreadable => f.write_str("note without pitch or duration left out"),
            ImportIssue::SmallNoteDropped => f.write_str("grace or cue note left out"),
            ImportIssue::TieDropped { line } => {
                write!(f, "tie to a different note removed in line {line}")
            }
            ImportIssue::SlurDropped { line } => {
                write!(f, "slur with one end removed in line {line}")
            }
            ImportIssue::RepeatIgnored => f.write_str("repeat or ending left out"),
            ImportIssue::TransposingPart => {
                f.write_str("transposing instrument; pitches are as written")
            }
            ImportIssue::LyricsIgnored => f.write_str("words under the notes not read"),
            ImportIssue::VoiceNamesGuessed => f.write_str("voice names are a guess"),
            ImportIssue::VoicingUnclear { lines } => {
                write!(f, "{lines} lines found; only the melody is returned")
            }
        }
    }
}

/// The score could not be turned into music at all. Deliberately **opaque**:
/// the XML crate's error type is flattened to text here and never named in the
/// public API (domain-kernel invariant §2).
pub struct ImportError {
    message: String,
    location: Option<(usize, usize)>,
}

impl ImportError {
    /// Build from a human-readable message, with a `(line, column)` if known.
    pub(crate) fn new(message: impl Into<String>, location: Option<(usize, usize)>) -> ImportError {
        ImportError {
            message: message.into(),
            location,
        }
    }

    /// `(line, column)` in the XML, 1-based, when the problem has one place.
    pub fn location(&self) -> Option<(usize, usize)> {
        self.location
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.location {
            Some((line, col)) => write!(f, "{} (at line {line}, column {col})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl fmt::Debug for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImportError")
            .field("message", &self.message)
            .field("location", &self.location)
            .finish()
    }
}

impl core::error::Error for ImportError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::pitch::Step;

    #[test]
    fn import_note_reads_as_a_plain_sentence() {
        let pitch = Pitch {
            step: Step::B,
            alter: -1,
            octave: 3,
        };
        let cases = [
            (
                Some(4),
                ImportIssue::NoteDropped { pitch },
                "measure 4: extra note Bb3 left out",
            ),
            (
                None,
                ImportIssue::VoicingUnclear { lines: 5 },
                "5 lines found; only the melody is returned",
            ),
            (
                Some(6),
                ImportIssue::ClefAssumed {
                    staff: 2,
                    bass: true,
                },
                "measure 6: clef of staff 2 not clear; bass clef assumed for this line",
            ),
            (
                None,
                ImportIssue::PageLeftOut { page: 2 },
                "the music of page 2 has another number of staves; left out",
            ),
            (
                Some(4),
                ImportIssue::LengthsAssumed,
                "measure 4: note lengths did not fit the bar; the likely ones used",
            ),
            (
                None,
                ImportIssue::AccompanimentLeftOut,
                "the accompaniment was left out",
            ),
            (
                None,
                ImportIssue::UnsungLineLeftOut { page: 2, line: 3 },
                "page 2, line 3 has no singers; left out",
            ),
            (
                Some(7),
                ImportIssue::KeyAssumed { staff: 2 },
                "measure 7: key signature of staff 2 not clear; the hymn's key used",
            ),
        ];
        for (measure, issue, expected) in cases {
            assert_eq!(ImportNote { measure, issue }.to_string(), expected);
        }
    }

    #[test]
    fn import_error_shows_its_place_when_it_has_one() {
        let placed = ImportError::new("bad", Some((3, 7)));
        assert_eq!(placed.to_string(), "bad (at line 3, column 7)");
        assert_eq!(placed.location(), Some((3, 7)));
        assert_eq!(ImportError::new("bad", None).to_string(), "bad");
    }
}
