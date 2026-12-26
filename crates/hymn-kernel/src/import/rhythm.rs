//! Repair of misread note lengths.
//!
//! OMR reads the heads of the notes well, but a stain can look like a dot, and a
//! faint dot gets lost. One wrong length then moves every later note of its
//! voice. A bar of a hymn says more than its single notes do: it has to be full,
//! and its voices mostly move together. [`Rhythm`] looks for the smallest set of
//! misreadings that explains what was read.

use std::collections::BTreeSet;

/// A note, a chord or a rest as it was read. Times are in ticks.
#[derive(Clone, Copy, Debug)]
pub(super) struct Beat {
    pub(super) is_rest: bool,
    /// The hole before it in its voice.
    pub(super) gap: u64,
    pub(super) length: u64,
}

/// One voice in one measure.
#[derive(Clone, Debug)]
pub(super) struct BeatLine {
    pub(super) staff: usize,
    pub(super) beats: Vec<Beat>,
}

/// Where a beat belongs: its start and its length. `None` for a rest that is not
/// there.
pub(super) type Place = Option<(u64, u64)>;

/// The measure that the notes are in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rhythm {
    /// The ticks of a whole note.
    pub(super) whole: u64,
    /// The ticks of a full bar.
    pub(super) bar: u64,
}

/// One way to read a voice so that it fills the measure.
#[derive(Clone)]
struct Reading {
    /// What its changes cost, without its holes.
    cost: u32,
    places: Vec<Place>,
    holes: Vec<Hole>,
}

#[derive(Clone, Copy)]
struct Hole {
    start: u64,
    end: u64,
    /// It was read, not put in.
    was_read: bool,
}

/// A length that is not the one read: the start of the note, the length read and
/// the new one.
type Change = (u64, u64, u64);

/// Reads one voice in every way that is not too far from what was read.
struct Reader<'a> {
    rhythm: Rhythm,
    beats: &'a [Beat],
    end: u64,
    found: Vec<Reading>,
}

/// Finds the readings of all voices that fit together best.
struct Search<'a> {
    voices: &'a [BeatLine],
    /// The readings of each voice, the best ones first.
    readings: &'a [Vec<Reading>],
    /// The readings chosen so far.
    chosen: Vec<&'a Reading>,
    best: Option<(u32, Vec<Vec<Place>>)>,
}

impl Rhythm {
    // What a misreading costs. The proportions were tried out on Nos. I-X of
    // "Christmas Carols New and Old"; moving any of them by a third or more
    // changed little.

    /// A dot more or less.
    const DOT: u32 = 10;
    /// Half or twice the length.
    const DOUBLE: u32 = 15;
    /// A rest that is not there.
    const NO_REST: u32 = 12;
    /// A hole that nothing explains.
    const HOLE: u32 = 15;
    /// A hole that was read as one.
    const READ_HOLE: u32 = 12;
    /// A hole where the other voice of the staff has notes: the two share them.
    const SHARED: u32 = 8;
    /// A measure that is not a full bar.
    const NOT_FULL: u32 = 15;
    /// Each time at which something starts: the voices mostly move together.
    const START: u32 = 16;
    /// The most that the changes in one voice may cost.
    const LIMIT: u32 = 45;
    /// How many readings of one voice are tried.
    const READINGS: usize = 14;
    /// With more voices than this the search takes long, and it is no hymn.
    const VOICES: usize = 5;

    /// The likely places of all beats, voice by voice. `None` when they are where
    /// they were read, or when no small change makes the voices fit.
    pub(super) fn repair(&self, voices: &[BeatLine]) -> Option<Vec<Vec<Place>>> {
        if voices.is_empty() || voices.len() > Self::VOICES || self.bar == 0 {
            return None;
        }
        let read: Vec<Vec<Place>> = voices.iter().map(BeatLine::as_read).collect();
        // A full bar first, so that it wins when the costs are the same.
        let mut ends = vec![self.bar];
        let lengths: BTreeSet<u64> = voices.iter().map(BeatLine::length).collect();
        ends.extend(
            lengths
                .into_iter()
                .filter(|end| *end > 0 && *end != self.bar),
        );
        let mut best: Option<(u32, Vec<Vec<Place>>)> = None;
        for end in ends {
            let readings: Vec<Vec<Reading>> = voices
                .iter()
                .map(|voice| Reader::all(*self, &voice.beats, end))
                .collect();
            let cost = if end == self.bar { 0 } else { Self::NOT_FULL };
            best = Search::best(voices, &readings, cost, best);
        }
        best.map(|(_, places)| places)
            .filter(|places| *places != read)
    }

    /// Every length that a note read as `length` may have, with its cost.
    fn lengths(&self, length: u64) -> Vec<(u64, u32)> {
        let mut lengths = vec![(length, 0)];
        // From a double whole note to a 32nd.
        let mut plain = (0..=6).map(|n| self.whole * 2 / (1 << n));
        let Some((plain, is_dotted)) = plain.find_map(|plain| {
            let is_dotted = length == plain / 2 * 3;
            (length == plain || is_dotted).then_some((plain, is_dotted))
        }) else {
            return lengths; // Part of a triplet.
        };
        let shortest = self.whole / 32;
        let changed = [
            (if is_dotted { plain } else { plain / 2 * 3 }, Self::DOT),
            (length * 2, Self::DOUBLE),
            (length / 2, Self::DOUBLE),
            (plain * 2, Self::DOUBLE),
        ];
        for (new, cost) in changed {
            if new >= shortest && !lengths.iter().any(|(old, _)| *old == new) {
                lengths.push((new, cost));
            }
        }
        lengths
    }
}

impl BeatLine {
    fn length(&self) -> u64 {
        self.beats.iter().map(|beat| beat.gap + beat.length).sum()
    }

    fn as_read(&self) -> Vec<Place> {
        let mut now = 0;
        self.beats
            .iter()
            .map(|beat| {
                let start = now + beat.gap;
                now = start + beat.length;
                Some((start, beat.length))
            })
            .collect()
    }
}

impl Reader<'_> {
    fn all(rhythm: Rhythm, beats: &[Beat], end: u64) -> Vec<Reading> {
        let mut reader = Reader {
            rhythm,
            beats,
            end,
            found: Vec::new(),
        };
        let nothing = Reading {
            cost: 0,
            places: Vec::new(),
            holes: Vec::new(),
        };
        reader.go_on(0, &nothing);
        let mut found = reader.found;
        found.sort_by_key(|r| r.cost + 10 * u32::try_from(r.holes.len()).unwrap_or(u32::MAX / 20));
        found.truncate(Rhythm::READINGS);
        found
    }

    /// Place the next beat in every way. `now` is the end of the last one.
    fn go_on(&mut self, now: u64, so_far: &Reading) {
        if now > self.end || so_far.cost > Rhythm::LIMIT {
            return;
        }
        let Some(&beat) = self.beats.get(so_far.places.len()) else {
            let mut done = so_far.clone();
            if now < self.end {
                done.holes.push(Hole {
                    start: now,
                    end: self.end,
                    was_read: false,
                });
            }
            self.found.push(done);
            return;
        };
        if beat.is_rest {
            let mut without = so_far.clone();
            without.cost += Rhythm::NO_REST;
            without.places.push(None);
            self.go_on(now, &without);
        }
        // At most one hole that was not read.
        let whole = self.rhythm.whole;
        let mut holes = vec![0];
        if so_far.holes.is_empty() {
            holes.extend([8, 4, 2, 1].map(|n| whole / n));
            holes.extend([8, 4].map(|n| whole / n * 3));
        }
        if beat.gap > 0 && !holes.contains(&beat.gap) {
            holes.push(beat.gap);
        }
        for hole in holes {
            let start = now + hole;
            for (length, cost) in self.rhythm.lengths(beat.length) {
                if hole > 0 && cost > Rhythm::DOT {
                    continue;
                }
                let mut next = so_far.clone();
                next.cost += cost;
                next.places.push(Some((start, length)));
                if hole > 0 {
                    next.holes.push(Hole {
                        start: now,
                        end: start,
                        was_read: hole == beat.gap,
                    });
                }
                self.go_on(start + length, &next);
            }
        }
    }
}

impl<'a> Search<'a> {
    /// The best readings together, if they are better than `best`.
    fn best(
        voices: &'a [BeatLine],
        readings: &'a [Vec<Reading>],
        cost: u32,
        best: Option<(u32, Vec<Vec<Place>>)>,
    ) -> Option<(u32, Vec<Vec<Place>>)> {
        let mut search = Search {
            voices,
            readings,
            chosen: Vec::new(),
            best,
        };
        search.go_on(cost, &BTreeSet::new(), &BTreeSet::new());
        search.best
    }

    /// Choose a reading for the next voice. `starts` are the times at which a
    /// voice before starts something, `changes` what was changed in them.
    fn go_on(&mut self, cost: u32, starts: &BTreeSet<u64>, changes: &BTreeSet<Change>) {
        if self.best.as_ref().is_some_and(|(best, _)| cost >= *best) {
            return;
        }
        let voice = self.chosen.len();
        let Some(readings) = self.readings.get(voice) else {
            let cost = cost + self.holes();
            if self.best.as_ref().is_none_or(|(best, _)| cost < *best) {
                let places = self.chosen.iter().map(|r| r.places.clone()).collect();
                self.best = Some((cost, places));
            }
            return;
        };
        for reading in readings {
            let mut cost = cost + reading.cost;
            let mut starts = starts.clone();
            let mut all_changes = changes.clone();
            for (beat, place) in self.voices[voice].beats.iter().zip(&reading.places) {
                let Some((start, length)) = *place else {
                    continue;
                };
                if starts.insert(start) {
                    cost += Rhythm::START;
                }
                if length != beat.length {
                    let change = (start, beat.length, length);
                    if changes.contains(&change) {
                        // The same misreading, seen in another voice. It costs a
                        // third.
                        cost -= if length * 2 == beat.length * 3 || length * 3 == beat.length * 2 {
                            Rhythm::DOT * 2 / 3
                        } else {
                            Rhythm::DOUBLE * 2 / 3
                        };
                    }
                    all_changes.insert(change);
                }
            }
            self.chosen.push(reading);
            self.go_on(cost, &starts, &all_changes);
            self.chosen.pop();
        }
    }

    /// What the holes of the chosen readings cost.
    fn holes(&self) -> u32 {
        let mut cost = 0;
        for (i, reading) in self.chosen.iter().enumerate() {
            for hole in &reading.holes {
                let is_shared = self.chosen.iter().enumerate().any(|(j, other)| {
                    let places = || other.places.iter().flatten();
                    j != i
                        && self.voices[j].staff == self.voices[i].staff
                        && places().any(|(start, _)| *start == hole.start)
                        && places().any(|(start, length)| start + length == hole.end)
                });
                cost += match (is_shared, hole.was_read) {
                    (true, _) => Rhythm::SHARED,
                    (false, true) => Rhythm::READ_HOLE,
                    (false, false) => Rhythm::HOLE,
                };
            }
        }
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Voices in short form: `"4 8 4. r8"`, with `_8` for a hole. The first two
    /// are on the upper staff, the others on the lower one.
    struct Bar;

    impl Bar {
        /// Six eighths.
        const SIX_EIGHT: u64 = 96;
        const FOUR_FOUR: u64 = 128;

        fn length(s: &str) -> u64 {
            let plain = 128 / s.trim_end_matches('.').parse::<u64>().unwrap();
            if s.ends_with('.') {
                plain / 2 * 3
            } else {
                plain
            }
        }

        fn show(ticks: u64) -> String {
            if ticks.is_multiple_of(3) {
                format!("{}.", 128 * 3 / 2 / ticks)
            } else {
                format!("{}", 128 / ticks)
            }
        }

        /// The voices after the repair, or `"as read"`.
        fn repair(bar: u64, voices: &[&str]) -> String {
            let lines: Vec<BeatLine> = voices
                .iter()
                .enumerate()
                .map(|(i, voice)| {
                    let mut gap = 0;
                    let mut beats = Vec::new();
                    for word in voice.split(' ') {
                        if let Some(hole) = word.strip_prefix('_') {
                            gap = Bar::length(hole);
                            continue;
                        }
                        beats.push(Beat {
                            is_rest: word.starts_with('r'),
                            gap,
                            length: Bar::length(word.trim_start_matches('r')),
                        });
                        gap = 0;
                    }
                    BeatLine {
                        staff: i / 2,
                        beats,
                    }
                })
                .collect();
            let Some(places) = (Rhythm { whole: 128, bar }).repair(&lines) else {
                return "as read".into();
            };
            let voice = |(line, places): (&BeatLine, &Vec<Place>)| {
                let mut now = 0;
                let mut words = Vec::new();
                for (beat, (start, length)) in line
                    .beats
                    .iter()
                    .zip(places)
                    .filter_map(|(beat, place)| Some((beat, (*place)?)))
                {
                    if start > now {
                        words.push(format!("_{}", Bar::show(start - now)));
                    }
                    let rest = if beat.is_rest { "r" } else { "" };
                    words.push(format!("{rest}{}", Bar::show(length)));
                    now = start + length;
                }
                words.join(" ")
            };
            let voices: Vec<String> = lines.iter().zip(&places).map(voice).collect();
            voices.join(" | ")
        }
    }

    #[test]
    fn a_bar_that_fits_stays_as_read() {
        for (bar, voices) in [
            (Bar::SIX_EIGHT, &["4 8 4 8", "4. 4."][..]),
            (Bar::FOUR_FOUR, &["2 4 4", "4 4 2", "2. 4", "4 r4 2"]),
            // The hole is where both voices have one note.
            (Bar::FOUR_FOUR, &["4 4 2", "4 _4 2"]),
        ] {
            assert_eq!(Bar::repair(bar, voices), "as read", "{voices:?}");
        }
    }

    #[test]
    fn an_extra_dot_goes_away() {
        // No. VIII of "Christmas Carols New and Old", bar 6: the tenor has a dot
        // too many, and the second note of the bass is too long.
        assert_eq!(
            Bar::repair(
                Bar::SIX_EIGHT,
                &["4 8 4 8", "4 8 4 8", "4. 8 4 8", "4 _8 4 4 8"]
            ),
            "4 8 4 8 | 4 8 4 8 | 4 8 4 8 | 4 8 4 8"
        );
    }

    #[test]
    fn a_lost_dot_comes_back() {
        assert_eq!(
            Bar::repair(Bar::SIX_EIGHT, &["4 8 4.", "4 8 4", "4 8 4."]),
            "4 8 4. | 4 8 4. | 4 8 4."
        );
        // In the middle, where it left a hole.
        assert_eq!(
            Bar::repair(Bar::FOUR_FOUR, &["4. 8 2", "4 _8 8 2"]),
            "4. 8 2 | 4. 8 2"
        );
    }

    #[test]
    fn the_same_misreading_in_two_voices_counts_as_one() {
        assert_eq!(
            Bar::repair(
                Bar::FOUR_FOUR,
                &["4 2 4 4", "4 2 4 4", "4 4 4 4", "4 4 4 4"]
            ),
            "4 4 4 4 | 4 4 4 4 | 4 4 4 4 | 4 4 4 4"
        );
    }

    #[test]
    fn a_short_bar_on_which_all_voices_agree_stays_short() {
        // An upbeat, or a bar that goes on in the next line.
        for voices in [&["4", "4", "4", "4"][..], &["4 4", "2", "4 4", "4 4"]] {
            assert_eq!(Bar::repair(Bar::FOUR_FOUR, voices), "as read");
        }
    }

    #[test]
    fn what_no_small_change_explains_stays_as_read() {
        assert_eq!(Bar::repair(Bar::FOUR_FOUR, &[]), "as read");
        let voices = ["16 16 16 16 16 16", "1 1 1"];
        assert_eq!(Bar::repair(Bar::FOUR_FOUR, &voices), "as read");
        let many = ["4 4 4"; 6];
        assert_eq!(Bar::repair(Bar::FOUR_FOUR, &many), "as read");
    }
}
