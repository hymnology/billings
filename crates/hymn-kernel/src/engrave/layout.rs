//! Page layout, decided in the kernel so it is the same on every run: which
//! phrases share a printed line, and how many verses print under the notes.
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
/// The space above the verses that print as text after the music.
const TEXT: u32 = 60;
/// One line of such a verse, and the space after the verse.
const TEXT_LINE: u32 = 30;
const TEXT_GAP: u32 = 36;

/// More verses than this under the notes are hard to read.
const MOST_VERSES: usize = 5;
/// How many points smaller the staff may get to save a page.
const MOST_SMALLER: u8 = 2;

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

    /// The staff size that puts the hymn on one page: the caller's, or else up
    /// to [`MOST_SMALLER`] points less. The caller's when that does not help,
    /// or when the caller chose the placement of the verses.
    pub(super) fn staff_size(hymn: &Hymn, opts: &EngraveOptions) -> u8 {
        let wanted = opts.staff_size;
        if opts.lyrics != LyricPlacement::OnePage {
            return wanted;
        }
        let Some(lines) = Self::printed_lines(hymn.arrangement()) else {
            return wanted;
        };
        let verses = Self::selected(hymn, opts);
        let mut page = Page::new(hymn, opts, &lines, &verses);
        let smallest = wanted.saturating_sub(MOST_SMALLER).max(1);
        (smallest..=wanted)
            .rev()
            .find(|&size| {
                page.height = Page::height(opts.paper, size);
                page.whole().is_some()
            })
            .unwrap_or(wanted)
    }

    /// Settle where the verses print: the placement, never
    /// [`LyricPlacement::OnePage`], and how many verses are under the notes. Any
    /// placement but `OnePage` is the caller's choice and stays.
    pub(super) fn placement(hymn: &Hymn, opts: &EngraveOptions) -> (LyricPlacement, usize) {
        let verses = Self::selected(hymn, opts);
        let most = verses.len().min(MOST_VERSES);
        let under_notes = match opts.lyrics {
            LyricPlacement::OnePage => Self::printed_lines(hymn.arrangement())
                .map_or(most, |lines| {
                    let page = Page::new(hymn, opts, &lines, &verses);
                    // All on one page, or else at least the music.
                    page.whole()
                        .unwrap_or(if page.holds(most, false) { most } else { 1 })
                })
                .min(verses.len()),
            LyricPlacement::VersesAfter => verses.len().min(1),
            LyricPlacement::Interlinear | LyricPlacement::BlockBelow => {
                return (opts.lyrics, verses.len());
            }
        };
        let placement = if under_notes < verses.len() {
            LyricPlacement::VersesAfter
        } else {
            LyricPlacement::Interlinear
        };
        (placement, under_notes)
    }
}

/// What decides the height of a hymn.
struct Page {
    /// For each printed line, whether every verse has words there. Only the first
    /// one has the words of the chorus.
    lines: Vec<bool>,
    /// The height of each verse as text after the music.
    texts: Vec<u32>,
    /// The height of the page, in tenths of a staff space.
    height: f32,
}

impl Page {
    fn new(hymn: &Hymn, opts: &EngraveOptions, lines: &[Range<usize>], verses: &[usize]) -> Page {
        let chorus = Lily::chorus_start(hymn);
        let text = |&verse: &usize| {
            let stanza = hymn.text().stanzas.get(verse);
            let lines = stanza.map_or(0, |s| s.lines.len()) + usize::from(chorus.is_some());
            Self::times(lines, TEXT_LINE).saturating_add(TEXT_GAP)
        };
        Page {
            lines: lines
                .iter()
                .map(|line| chorus.is_none_or(|chorus| line.start < chorus))
                .collect(),
            texts: verses.iter().map(text).collect(),
            height: Self::height(opts.paper, opts.staff_size),
        }
    }

    fn height(paper: Paper, staff_size: u8) -> f32 {
        (paper.height_um() - MARGINS_UM) as f32 / (TENTH_SPACE_UM * f32::from(staff_size))
    }

    fn times(count: usize, height: u32) -> u32 {
        u32::try_from(count).map_or(u32::MAX, |n| n.saturating_mul(height))
    }

    /// How many verses are under the notes when the page holds the whole hymn:
    /// as many as may be, or else one.
    fn whole(&self) -> Option<usize> {
        [self.texts.len().min(MOST_VERSES), 1]
            .into_iter()
            .find(|&n| self.holds(n, true))
    }

    /// Whether the page holds the music with this many verses under the notes,
    /// and, when `with_text` says so, the other verses after it.
    fn holds(&self, under_notes: usize, with_text: bool) -> bool {
        let words = |&has_all: &bool| {
            if has_all {
                under_notes
            } else {
                under_notes.min(1)
            }
        };
        let music = self
            .lines
            .iter()
            .map(|line| Self::times(words(line), VERSE).saturating_add(SYSTEM))
            .fold(0, u32::saturating_add);
        let mut height = HEADER.saturating_add(music).saturating_sub(SYSTEM_GAP);
        let after = self.texts.get(under_notes..).unwrap_or_default();
        if with_text && !after.is_empty() {
            // Two columns; the higher one counts.
            let column = |texts: &[u32]| texts.iter().copied().fold(0, u32::saturating_add);
            let columns = after.chunks(after.len().div_ceil(2)).map(column);
            height = height
                .saturating_add(TEXT)
                .saturating_add(columns.max().unwrap_or(0));
        }
        height as f32 <= self.height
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
    fn engrave_layout_page_holds_counts_verses_paper_and_size() {
        let page = |lines: &[bool], paper, staff_size| Page {
            lines: lines.to_vec(),
            texts: vec![156; 8],
            height: Page::height(paper, staff_size),
        };
        let lofty = [true; 4];
        assert!(page(&lofty, Paper::A4, 16).holds(5, false));
        assert!(!page(&lofty, Paper::A4, 26).holds(5, false));
        // Seven verses of God rest you merry fill an A4 page; Letter is shorter.
        let god_rest = [true, true, true, false, false];
        assert!(page(&god_rest, Paper::A4, 16).holds(7, false));
        assert!(!page(&god_rest, Paper::Letter, 16).holds(7, false));
        // The First Nowell does not fit.
        let nowell = [true, true, true, true, false, false];
        assert!(!page(&nowell, Paper::A4, 16).holds(6, false));
        assert!(!page(&[true], Paper::A4, 16).holds(usize::MAX, false));
        // The text after the music counts too, the higher column of two.
        assert!(page(&[true; 2], Paper::A4, 16).holds(1, true));
        assert!(page(&[true; 5], Paper::A4, 16).holds(1, false));
        assert!(!page(&[true; 5], Paper::A4, 16).holds(1, true));
    }
}
