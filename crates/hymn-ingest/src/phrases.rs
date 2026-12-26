//! Cut the music into phrases, one for each line of the words.
//!
//! homr reads a hymn as one long phrase. The words say how many lines there are
//! and how many syllables each has; a long note or a rest, and the same place in
//! the bar, show where a phrase can end. No single hint is enough: homr loses
//! some slurs, so there can be more notes than syllables, and OCR loses words.

use hymn_kernel::tune::duration::Dur;
use hymn_kernel::tune::melody::{Event, Melody, Phrase, SlurFlag};
use hymn_kernel::tune::{Voice, Voicing};

/// Finds the places to cut.
pub struct PhraseCutter;

/// A note that starts a syllable.
struct Onset {
    /// When it starts, in ticks.
    at: u64,
    /// What it costs to start a phrase here. `None` when a voice holds a note.
    cost: Option<u32>,
}

impl PhraseCutter {
    /// Ticks in a whole note. Every length that hymns use is a whole number.
    const WHOLE: u64 = 5760;
    /// A syllable for which there is no note, and a note without a syllable. The
    /// second one is a little more likely: a slur was not read.
    const NOTE_MISSING: u32 = 10;
    const NOTE_LEFT: u32 = 8;
    /// The most that a wrong number of notes costs.
    const MOST_FOR_NOTES: u32 = 80;
    /// The last note is no longer than usual, or only a little.
    const SHORT_END: u32 = 30;
    const HALF_LONG_END: u32 = 15;
    /// The phrase does not start where the first one does in the bar.
    const HALF_BAR_OFF: u32 = 10;
    const OFF: u32 = 20;
    /// Each note after the last line, up to four.
    const AFTER_THE_END: u32 = 15;
    /// More notes than this are no phrase.
    const LONGEST: usize = 26;

    /// Cut all voices at the same places. `lengths` are the syllables that each
    /// line may have. `None` when there is nothing to cut, or no way to do it.
    pub fn cut(voices: &Voicing, lengths: &[Vec<usize>], bar: Option<Dur>) -> Option<Voicing> {
        if lengths.len() < 2 {
            return None;
        }
        let onsets = Self::onsets(voices, bar.map_or(Self::WHOLE, Self::ticks));
        let starts = Self::starts(&onsets, lengths)?;
        let cut = |voicing: Voicing, (voice, melody): (Voice, &Melody)| {
            voicing.with(voice, Self::cut_at(melody, &starts))
        };
        Some(voices.iter().fold(Voicing::new(), cut))
    }

    fn ticks(d: Dur) -> u64 {
        u64::from(d.num()) * Self::WHOLE / u64::from(d.den())
    }

    /// Every event with its start and whether it starts a syllable.
    fn timed(melody: &Melody) -> Vec<(u64, &Event, bool)> {
        let (mut now, mut tied) = (0, false);
        let mut timed = Vec::new();
        for event in melody.phrases.iter().flat_map(|p| &p.events) {
            let is_held = matches!(event, Event::Note { slur, .. }
                if tied || *slur == SlurFlag::Continue);
            timed.push((now, event, !is_held));
            tied = matches!(event, Event::Note { tie: true, .. });
            now += Self::ticks(event.dur());
        }
        timed
    }

    /// The syllables of the top voice, and how well a phrase starts at each.
    fn onsets(voices: &Voicing, bar: u64) -> Vec<Onset> {
        let mut parts = voices.iter().map(|(_, melody)| Self::timed(melody));
        let Some(top) = parts.next() else {
            return Vec::new();
        };
        let free: Vec<Vec<u64>> = parts
            .map(|part| part.iter().filter(|e| e.2).map(|e| e.0).collect())
            .collect();
        let mut lengths: Vec<u64> = top.iter().map(|e| Self::ticks(e.1.dur())).collect();
        lengths.sort_unstable();
        let usual = lengths.get(lengths.len() / 2).copied().unwrap_or(0);

        let is_note = |event: &Event| matches!(event, Event::Note { .. });
        let mut onsets: Vec<Onset> = Vec::new();
        for (i, (at, event, is_free)) in top.iter().enumerate() {
            if !is_free || !is_note(event) {
                continue;
            }
            let (first, last) = (onsets.first(), onsets.last());
            let (first, last) = (first.map_or(*at, |o| o.at), last.map_or(*at, |o| o.at));
            let after_rest = i > 0 && !is_note(top[i - 1].1);
            let held = at - last;
            let end = if after_rest || held >= 2 * usual {
                0
            } else if held > usual {
                Self::HALF_LONG_END
            } else {
                Self::SHORT_END
            };
            let place = match (at - first) % bar.max(1) {
                0 => 0,
                off if off * 2 == bar => Self::HALF_BAR_OFF,
                _ => Self::OFF,
            };
            let is_open = free.iter().all(|starts| starts.binary_search(at).is_ok());
            onsets.push(Onset {
                at: *at,
                cost: is_open.then_some(end + place),
            });
        }
        onsets
    }

    /// When each phrase after the first one starts.
    fn starts(onsets: &[Onset], lengths: &[Vec<usize>]) -> Option<Vec<u64>> {
        let count = onsets.len();
        // The cheapest way to each onset, and the ends on that way.
        let mut ways: Vec<Option<(u32, Vec<usize>)>> = vec![None; count + 1];
        ways[0] = Some((0, Vec::new()));
        for length in lengths {
            let mut next: Vec<Option<(u32, Vec<usize>)>> = vec![None; count + 1];
            for (from, way) in ways.iter().enumerate() {
                let Some((so_far, ends)) = way else { continue };
                let reach = next.iter_mut().enumerate().skip(from + 1);
                for (to, slot) in reach.take(Self::LONGEST) {
                    let start = onsets.get(to).map_or(Some(0), |onset| onset.cost);
                    let Some(start) = start else { continue };
                    let cost = so_far + start + Self::notes_cost(to - from, length);
                    if slot.as_ref().is_none_or(|(best, _)| cost < *best) {
                        let mut ends = ends.clone();
                        ends.push(to);
                        *slot = Some((cost, ends));
                    }
                }
            }
            ways = next;
        }
        let after = |at: usize| {
            (0..count - at)
                .take(4)
                .map(|_| Self::AFTER_THE_END)
                .sum::<u32>()
        };
        let ways = (0..).zip(ways).filter_map(|(at, way)| Some((at, way?)));
        let (_, (_, ends)) = ways.min_by_key(|(at, (cost, _))| cost + after(*at))?;
        // What is left over, a second setting perhaps, is a phrase of its own.
        Some(
            ends.iter()
                .filter_map(|&i| Some(onsets.get(i)?.at))
                .collect(),
        )
    }

    /// What it costs to sing a line to so many notes.
    fn notes_cost(notes: usize, lengths: &[usize]) -> u32 {
        let cost = |&syllables: &usize| {
            let off = u32::try_from(notes.abs_diff(syllables)).unwrap_or(u32::MAX);
            let each = if notes < syllables {
                Self::NOTE_MISSING
            } else {
                Self::NOTE_LEFT
            };
            off.saturating_mul(each).min(Self::MOST_FOR_NOTES)
        };
        lengths.iter().map(cost).min().unwrap_or(0)
    }

    fn cut_at(melody: &Melody, starts: &[u64]) -> Melody {
        let mut phrases = vec![Phrase::default()];
        for (at, event, _) in Self::timed(melody) {
            if starts.contains(&at) {
                phrases.push(Phrase::default());
            }
            if let Some(phrase) = phrases.last_mut() {
                phrase.events.push(*event);
            }
        }
        Melody::new(phrases)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hymn_kernel::tune::pitch::{Pitch, Step};

    struct Fixture;

    impl Fixture {
        /// Notes by their length in quarters; `-` before one: slurred to the last
        /// one, `r`: a rest.
        fn melody(notes: &str) -> Melody {
            let events = notes.split_whitespace().map(|note| {
                let length = note.trim_start_matches(['-', 'r']);
                let dur = Dur::new(length.parse().unwrap(), 4).unwrap();
                if note.starts_with('r') {
                    return Event::Rest { dur };
                }
                let pitch = Pitch {
                    step: Step::G,
                    alter: 0,
                    octave: 4,
                };
                let slur = if note.starts_with('-') {
                    SlurFlag::Continue
                } else {
                    SlurFlag::None
                };
                Event::Note {
                    pitch,
                    dur,
                    tie: false,
                    slur,
                    fermata: false,
                }
            });
            Melody::new(vec![Phrase::new(events.collect())])
        }

        /// How many events each phrase of each voice has.
        fn cut(voices: &[&str], lengths: &[usize]) -> Option<Vec<Vec<usize>>> {
            let all = [Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass];
            let voicing = all.into_iter().zip(voices);
            let voicing = voicing.fold(Voicing::new(), |v, (voice, notes)| {
                v.with(voice, Self::melody(notes))
            });
            let lengths: Vec<_> = lengths.iter().map(|&n| vec![n]).collect();
            let cut = PhraseCutter::cut(&voicing, &lengths, Dur::new(4, 4))?;
            let sizes = |m: &Melody| m.phrases.iter().map(|p| p.events.len()).collect();
            Some(cut.iter().map(|(_, melody)| sizes(melody)).collect())
        }
    }

    #[test]
    fn each_line_of_words_gets_its_notes_in_every_voice() {
        let cut = Fixture::cut(
            &["1 1 1 1 1 1 2 1 1 1 1 4", "2 2 2 2 4 4", "4 4 4 4"],
            &[7, 5],
        );
        assert_eq!(cut, Some(vec![vec![7, 5], vec![4, 2], vec![2, 2]]));
    }

    #[test]
    fn a_long_note_shows_the_end_when_slurs_were_not_read() {
        // Seven notes for five syllables.
        let cut = Fixture::cut(&["1 1 1 1 1 1 2 1 1 1 1 4"], &[5, 5]);
        assert_eq!(cut, Some(vec![vec![7, 5]]));
        // A slur that was read counts once, a rest not at all.
        let cut = Fixture::cut(&["1 1 1 -1 1 1 1 r1 1 1 2 4"], &[6, 4]);
        assert_eq!(cut, Some(vec![vec![8, 4]]));
    }

    #[test]
    fn no_voice_is_cut_inside_a_note() {
        // The bass holds its second note over every place.
        let cut = Fixture::cut(&["1 1 2 1 1 2 4", "3 9"], &[3, 4]);
        assert_eq!(cut, None);
        let cut = Fixture::cut(&["1 1 2 1 1 2 4", "4 4 4"], &[3, 4]);
        assert_eq!(cut, Some(vec![vec![3, 4], vec![1, 2]]));
    }

    #[test]
    fn a_second_setting_stays_in_one_piece() {
        let cut = Fixture::cut(
            &["1 1 2 1 1 2 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 4"],
            &[3, 3],
        );
        assert_eq!(cut, Some(vec![vec![3, 3, 21]]));
    }

    #[test]
    fn one_line_or_none_is_not_cut() {
        assert_eq!(Fixture::cut(&["1 1 2"], &[3]), None);
        assert_eq!(Fixture::cut(&["1 1 2"], &[]), None);
        // More lines than notes.
        assert_eq!(Fixture::cut(&["2 2"], &[1, 1, 1]), None);
    }
}
