//! Page layout, decided in the kernel so it is the same on every run: which
//! phrases share a printed line, and whether every verse fits under the notes
//! of a one-page hymn.
//!
//! LilyPond alone knows the exact height of a page. The estimate here is
//! measured from its output; hymn-render's `one_page` tests hold it to the
//! real page count of the corpus.

use core::ops::Range;

use crate::hymn::Hymn;
use crate::tune::duration::Dur;
use crate::tune::{Arrangement, Voice};

use super::Lily;
use super::{EngraveOptions, LyricPlacement, Paper};

/// Bars on a printed line.
const BARS: u32 = 4;

// Heights in tenths of a staff space (the gap between two staff lines), at
// LilyPond's default spacing.
/// Title, credits and caption.
const HEADER: u32 = 190;
/// One printed line of music (both staves and the gap to the next line),
/// without words.
const SYSTEM: u32 = 250;
/// The gap to the next line, which the last line on a page does not need.
const SYSTEM_GAP: u32 = 90;
/// One verse under the notes of one printed line.
const VERSE: u32 = 28;

/// LilyPond's default top and bottom margins together, in micrometers.
const MARGINS_UM: u32 = 15_000;
/// A tenth of a staff space, in micrometers, per point of staff size.
const TENTH_SPACE_UM: f32 = 8.79;

impl Paper {
    fn height_um(self) -> u32 {
        match self {
            Paper::A4 => 297_000,
            Paper::Letter => 279_400,
        }
    }
}

impl Lily {
    /// The phrases on each printed line, as index ranges.
    ///
    /// A line holds whole phrases and comes as near to four bars as they
    /// allow; a tie goes to the longer line. Bars of at most a half note (2/4,
    /// 3/8) are short, so there a line holds eight. A last line of less than
    /// half that joins the line before it.
    ///
    /// `None` when the setting has no measurable bars, or has a line more than
    /// twice that long. Then LilyPond breaks the lines.
    pub(super) fn printed_lines(arr: &Arrangement) -> Option<Vec<Range<usize>>> {
        let double = |d: Dur| d.checked_add(d);
        let bar = arr.time.bar()?;
        let bars = if double(bar)? <= Dur::whole() {
            2 * BARS
        } else {
            BARS
        };
        let full = (0..bars).try_fold(Dur::zero(), |sum, _| sum.checked_add(bar))?;
        let twice_full = double(full)?;

        let melody = Self::first_voice(arr)?;
        let mut lines: Vec<(Range<usize>, Dur)> = Vec::new();
        for (i, phrase) in melody.phrases.iter().enumerate() {
            let length = phrase.duration()?;
            match lines.last_mut() {
                // Nearer to `full` with this phrase than without it.
                Some((line, sum)) if double(*sum)?.checked_add(length)? <= twice_full => {
                    line.end = i + 1;
                    *sum = sum.checked_add(length)?;
                }
                _ => lines.push((i..i + 1, length)),
            }
        }
        if let [.., (before, sum), (last, short)] = lines.as_mut_slice()
            && double(*short)? < full
        {
            before.end = last.end;
            *sum = sum.checked_add(*short)?;
            lines.pop();
        }
        lines
            .iter()
            .all(|(_, sum)| *sum <= twice_full)
            .then(|| lines.into_iter().map(|(line, _)| line).collect())
    }

    /// The highest voice present: it carries the words and the line breaks.
    fn first_voice(arr: &Arrangement) -> Option<&crate::tune::melody::Melody> {
        [Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass]
            .into_iter()
            .find_map(|v| arr.part(v))
    }

    /// The phrase that opens the chorus, when the tune carries the text's
    /// refrain: the first one after a stanza's own phrases.
    pub(super) fn chorus_start(hymn: &Hymn) -> Option<usize> {
        let alignment = hymn.alignment();
        alignment.refrain.as_ref()?;
        alignment.stanzas.first().map(|s| s.phrases.len())
    }

    /// Settle [`LyricPlacement::OnePage`] for this hymn: every verse under the
    /// notes when that fits one page, else [`LyricPlacement::VersesAfter`].
    /// Any other placement is the caller's choice and stays.
    pub(super) fn placement(hymn: &Hymn, opts: &EngraveOptions) -> LyricPlacement {
        if opts.lyrics != LyricPlacement::OnePage {
            return opts.lyrics;
        }
        let verses = Self::selected(hymn, opts).len();
        // Only the first verse prints the chorus under its notes.
        let chorus = Self::chorus_start(hymn).unwrap_or(usize::MAX);
        let Some(lines) = Self::printed_lines(hymn.arrangement()) else {
            return LyricPlacement::Interlinear;
        };
        let words = lines
            .iter()
            .map(|line| {
                if line.start < chorus {
                    verses
                } else {
                    verses.min(1)
                }
            })
            .collect::<Vec<_>>();
        if Self::fits_one_page(&words, opts.paper, opts.staff_size) {
            LyricPlacement::Interlinear
        } else {
            LyricPlacement::VersesAfter
        }
    }

    /// Whether a hymn fits one page, given the number of verses under each
    /// printed line.
    fn fits_one_page(verses: &[usize], paper: Paper, staff_size: u8) -> bool {
        let verse = |n: &usize| u32::try_from(*n).map_or(u32::MAX, |n| n.saturating_mul(VERSE));
        let music = verses
            .iter()
            .map(|n| verse(n).saturating_add(SYSTEM))
            .fold(0, u32::saturating_add);
        let height = HEADER.saturating_add(music).saturating_sub(SYSTEM_GAP);
        height as f32 * TENTH_SPACE_UM * f32::from(staff_size)
            <= (paper.height_um() - MARGINS_UM) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::Voicing;
    use crate::tune::duration::TimeSig;
    use crate::tune::melody::{Event, Melody, Phrase};

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        /// A soprano of rests whose phrases last the given numbers of beats.
        fn phrases(time: (u8, u8), beats: &[u32]) -> Arrangement {
            let phrases = beats
                .iter()
                .map(|&n| {
                    Phrase::new(vec![Event::Rest {
                        dur: Dur::new(n, u32::from(time.1)).unwrap(),
                    }])
                })
                .collect();
            Arrangement {
                time: TimeSig {
                    beats: time.0,
                    unit: time.1,
                },
                voices: Voicing::new().with(Voice::Soprano, Melody::new(phrases)),
                ..Arrangement::azmon_satb()
            }
        }

        fn lines(time: (u8, u8), beats: &[u32]) -> Option<Vec<Range<usize>>> {
            Lily::printed_lines(&Self::phrases(time, beats))
        }
    }

    #[test]
    fn engrave_layout_lily_printed_lines_put_four_bars_on_a_line() {
        // Come ye lofty: eight two-bar phrases.
        assert_eq!(
            Fixture::lines((4, 4), &[8; 8]),
            Some(vec![0..2, 2..4, 4..6, 6..8])
        );
        // A Virgin unspotted: four-bar phrases.
        assert_eq!(
            Fixture::lines((3, 4), &[12; 3]),
            Some(vec![0..1, 1..2, 2..3])
        );
    }

    #[test]
    fn engrave_layout_lily_printed_lines_take_the_nearest_phrase_end() {
        // God rest you merry, in quarter notes: 3.75 bars stay one line.
        assert_eq!(
            Fixture::lines((4, 4), &[8, 8, 8, 8, 8, 7, 12, 4, 13]),
            Some(vec![0..2, 2..4, 4..6, 6..8, 8..9])
        );
        // Three bars or five are equally near four: take five.
        assert_eq!(Fixture::lines((4, 4), &[12, 8, 16]), Some(vec![0..2, 2..3]));
    }

    #[test]
    fn engrave_layout_lily_printed_lines_hold_eight_short_bars() {
        // Jesu, hail: the last three bars join the line before.
        assert_eq!(
            Fixture::lines((2, 4), &[8, 8, 8, 8, 4, 4, 8, 8, 6, 6]),
            Some(vec![0..2, 2..4, 4..7, 7..10])
        );
    }

    #[test]
    fn engrave_layout_lily_printed_lines_leave_what_they_cannot_measure() {
        assert_eq!(Fixture::lines((4, 4), &[36]), None);
        let mut arr = Fixture::phrases((4, 4), &[8]);
        arr.time.unit = 0;
        assert_eq!(Lily::printed_lines(&arr), None);
        arr = Fixture::phrases((4, 4), &[8]);
        arr.voices = Voicing::new();
        assert_eq!(Lily::printed_lines(&arr), None);
    }

    #[test]
    fn engrave_layout_lily_fits_one_page_counts_verses_paper_and_size() {
        let lofty = [5; 4];
        assert!(Lily::fits_one_page(&lofty, Paper::A4, 16));
        assert!(!Lily::fits_one_page(&lofty, Paper::A4, 26));
        // God rest you merry fills an A4 page; Letter is shorter.
        let god_rest = [7, 7, 7, 1, 1];
        assert!(Lily::fits_one_page(&god_rest, Paper::A4, 16));
        assert!(!Lily::fits_one_page(&god_rest, Paper::Letter, 16));
        // The First Nowell does not fit.
        assert!(!Lily::fits_one_page(&[6, 6, 6, 6, 1, 1], Paper::A4, 16));
        assert!(!Lily::fits_one_page(&[usize::MAX], Paper::A4, 16));
    }
}
