//! The MusicXML mapper, tuned to what Audiveris and homr write.
//!
//! It works in three steps:
//!
//! 1. [`Reader`] walks the XML and puts every note on a time grid, sorted by
//!    measure, staff and voice.
//! 2. [`StaffBar`] turns the voices of one staff in one measure into its lines.
//!    Voice numbers are not reliable: OMR opens a new voice whenever stems part,
//!    and leaves a hole where two voices share a stem or a note.
//! 3. [`Line`] joins the measures of one line and settles its ties, slurs and beams.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use roxmltree::{Document, Node, ParsingOptions};

use super::rhythm::{Beat, BeatLine, Place, Rhythm};
use super::{ImportError, ImportIssue, ImportNote, ImportedSetting};
use crate::tune::duration::{Dur, Key, Mode, TimeSig};
use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
use crate::tune::pitch::{Pitch, PitchClass, Step};
use crate::tune::{PrintedSystem, Voice, Voicing};

/// The MusicXML side of the seam. Every function is an associated function, so
/// call sites name the format: `MusicXml::setting_from_str(..)`.
pub struct MusicXml;

impl MusicXml {
    /// Read an uncompressed `score-partwise` document. A compressed `.mxl` file
    /// must be unzipped first; that is an adapter's job.
    ///
    /// Not read, and not reported: dynamics, articulations, chord symbols,
    /// page layout, titles and credits.
    ///
    /// # Errors
    ///
    /// Only when there is no music to return: the text is not XML, it is not a
    /// `score-partwise` document, it has no pitched note, or its durations do
    /// not fit the kernel's. Everything else is a note in
    /// [`ImportedSetting::notes`].
    pub fn setting_from_str(xml: &str) -> Result<ImportedSetting, ImportError> {
        Self::setting_with_missing_clefs(xml, &[])
    }

    /// Like [`MusicXml::setting_from_str`], for a file whose recognizer said on
    /// which staves it found no clef. Their notes are renamed: the lowest staff
    /// of a line gets a bass clef, every other staff keeps the treble clef.
    ///
    /// # Errors
    ///
    /// As [`MusicXml::setting_from_str`].
    pub fn setting_with_missing_clefs(
        xml: &str,
        missing: &[MissingClef],
    ) -> Result<ImportedSetting, ImportError> {
        let doc = Self::parse(xml)?;
        let mut reader = Reader::read(Self::score(&doc)?)?;
        reader.settle_key();
        reader.assume_clefs(missing);
        reader.into_setting()
    }

    /// Read a hymn whose pages are a file each, as homr writes them. Each page
    /// comes with its number in the hymn; pages without music are not given.
    ///
    /// homr takes printed lines for different instruments when their brackets do
    /// not look alike. A file with several pairs of a treble and a bass staff is
    /// taken as one pair, and its lines are put in the order in which they stand
    /// on the page.
    ///
    /// Two staves with a brace are a piano or an organ. It is left out, and so
    /// are lines in which nobody sings. The voices of such a hymn come together
    /// on two staves, also where the page has a solo or a staff for each voice.
    ///
    /// # Errors
    ///
    /// As [`MusicXml::setting_from_str`], for any of the pages.
    pub fn setting_from_pages(pages: &[(u32, &str)]) -> Result<ImportedSetting, ImportError> {
        let docs = pages
            .iter()
            .map(|(number, xml)| Ok((*number, Self::parse(xml)?)))
            .collect::<Result<Vec<_>, ImportError>>()?;
        let roots = docs
            .iter()
            .map(|(number, doc)| Ok((*number, Self::score(doc)?)))
            .collect::<Result<Vec<_>, ImportError>>()?;
        let mut reader = Reader::read_pages(&roots)?;
        reader.settle_key();
        reader.assume_clefs(&[]);
        reader.into_setting()
    }

    fn parse(xml: &str) -> Result<Document<'_>, ImportError> {
        // Audiveris writes a DOCTYPE line, which the parser refuses by default.
        // No external entity is ever fetched.
        let options = ParsingOptions {
            allow_dtd: true,
            ..ParsingOptions::default()
        };
        Document::parse_with_options(xml, options).map_err(|err| {
            let pos = err.pos();
            ImportError::new(
                format!("not readable as XML: {err}"),
                Some((pos.row as usize, pos.col as usize)),
            )
        })
    }

    fn score<'a, 'i>(doc: &'a Document<'i>) -> Result<Node<'a, 'i>, ImportError> {
        let root = doc.root_element();
        if root.has_tag_name("score-partwise") {
            return Ok(root);
        }
        let found = root.tag_name().name();
        Err(ImportError::new(
            format!("expected a score-partwise document, found <{found}>"),
            None,
        ))
    }

    /// The first child element with this name.
    fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
        node.children().find(|c| c.has_tag_name(name))
    }

    /// The trimmed text of the first child element with this name.
    fn text<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
        Self::child(node, name)?.text().map(str::trim)
    }

    /// The first child's text as a number.
    fn number<T: core::str::FromStr>(node: Node<'_, '_>, name: &str) -> Option<T> {
        Self::text(node, name)?.parse().ok()
    }
}

/// A staff on which the recognizer found no clef where the line starts. It
/// names such notes as if the staff had a treble clef, and the MusicXML does
/// not say so. Audiveris tells it only in its log.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct MissingClef {
    /// The page (Audiveris: "sheet"), counted from 1.
    pub page: u32,
    /// The staff, counted from 1 at the top of the page.
    pub staff: usize,
}

/// One staff of the score: part index, then staff number inside the part. The
/// derived order is score order, top to bottom.
type StaffId = (usize, u32);

/// One note head on a stem.
#[derive(Clone, Copy)]
struct Head {
    pitch: Pitch,
    /// The sharp, flat or natural printed before the note itself.
    accidental: Option<i8>,
    tie: bool,
    slurs: SlurEnds,
}

/// How many slurs start and stop at one place.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct SlurEnds {
    starts: usize,
    stops: usize,
}

/// The place of a stem in the longest beam it hangs on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Beam {
    /// The first stem.
    Begin,
    /// A later stem.
    Joined,
}

impl Beam {
    /// `None` for a note without a beam. Shorter beams of the same group and
    /// hooks have higher numbers.
    fn of(note: Node<'_, '_>) -> Option<Beam> {
        let beam = note
            .children()
            .filter(|n| n.has_tag_name("beam"))
            .find(|n| n.attribute("number").is_none_or(|number| number == "1"))?;
        match beam.text()?.trim() {
            "begin" => Some(Beam::Begin),
            "continue" | "end" => Some(Beam::Joined),
            _ => None,
        }
    }
}

impl Head {
    /// Sounding height in semitones, then the letter, so B# is below C.
    fn height(&self) -> (i32, i8) {
        let p = self.pitch;
        let semitones =
            i32::from(p.octave) * 12 + i32::from(p.step.natural_semitone()) + i32::from(p.alter);
        (semitones, p.step.index())
    }
}

/// One stem (a note or a chord) or one rest, on the measure's time grid.
#[derive(Clone)]
struct Entry {
    start: u64,
    end: u64,
    /// Empty for a rest.
    heads: Vec<Head>,
    /// A rest that lasts as long as the measure, whatever its duration says.
    whole_measure: bool,
    stem_up: Option<bool>,
    fermata: bool,
    beam: Option<Beam>,
}

impl Entry {
    /// The slur ends for one head: its own, or else those of a head on the same
    /// stem, because one slur can be drawn for both voices.
    fn slurs(&self, head: Option<Head>) -> SlurEnds {
        head.into_iter()
            .chain(self.heads.iter().copied())
            .map(|h| h.slurs)
            .find(|s| *s != SlurEnds::default())
            .unwrap_or_default()
    }
}

/// What one voice number holds in one staff of one measure.
#[derive(Clone, Default)]
struct Track {
    entries: Vec<Entry>,
}

impl Track {
    /// What stands one after the other. Heads that start together are one beat,
    /// even when their lengths were read as different.
    fn beats(&self) -> Vec<Beat> {
        let mut now = 0;
        self.entries
            .chunk_by(|a, b| a.start == b.start)
            .map(|stem| {
                let Entry { start, end, .. } = stem[0];
                let gap = start.saturating_sub(now);
                now = end;
                Beat {
                    is_rest: stem[0].heads.is_empty(),
                    gap,
                    length: end - start,
                }
            })
            .collect()
    }

    /// Move the beats to new places, and take away those that have none.
    fn move_to(&mut self, places: &[Place]) {
        let stems = self.entries.chunk_by(|a, b| a.start == b.start);
        self.entries = stems
            .zip(places)
            .filter_map(|(stem, place)| {
                let (start, length) = (*place)?;
                let mut entry = stem[0].clone();
                (entry.start, entry.end) = (start, start + length);
                for other in &stem[1..] {
                    entry.heads.extend(&other.heads);
                    entry.fermata |= other.fermata;
                    entry.beam = entry.beam.or(other.beam);
                }
                Some(entry)
            })
            .collect();
    }

    fn overlaps(&self, other: &Track) -> bool {
        self.entries.iter().any(|a| {
            other
                .entries
                .iter()
                .any(|b| a.start < b.end && b.start < a.end)
        })
    }

    /// The track without its rests.
    fn sung(&self) -> Track {
        let mut sung = self.clone();
        sung.entries.retain(|e| !e.heads.is_empty());
        sung
    }

    /// `Some(true)` when most stems point up, `None` when undecided.
    fn stems_up(&self) -> Option<bool> {
        let count = |up| {
            self.entries
                .iter()
                .filter(|e| e.stem_up == Some(up))
                .count()
        };
        match count(true).cmp(&count(false)) {
            core::cmp::Ordering::Greater => Some(true),
            core::cmp::Ordering::Less => Some(false),
            core::cmp::Ordering::Equal => None,
        }
    }

    /// The average height of the notes; `None` when there are only rests. In
    /// thousandths of a semitone, to stay clear of floats.
    fn mean_height(&self) -> Option<i64> {
        let heights = || self.entries.iter().flat_map(|e| &e.heads);
        let count = i64::try_from(heights().count()).ok().filter(|c| *c > 0)?;
        let sum: i64 = heights().map(|h| i64::from(h.height().0)).sum();
        Some(sum * 1000 / count)
    }

    /// Whether this track is the upper one of two. Stems decide first, then
    /// height. Beside a voice that only rests, the stem of the singing voice
    /// decides; without one, the singing voice counts as the upper.
    fn is_above(&self, other: &Track) -> bool {
        match (self.stems_up(), other.stems_up()) {
            (Some(a), Some(b)) if a != b => a,
            _ => match (self.mean_height(), other.mean_height()) {
                (Some(a), Some(b)) => a >= b,
                (None, Some(_)) => other.stems_up() == Some(false),
                (Some(_), None) => self.stems_up() != Some(false),
                (None, None) => true,
            },
        }
    }
}

/// The upper or the lower line of a staff.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Upper,
    Lower,
}

impl Side {
    fn head(self, entry: &Entry) -> Option<Head> {
        let heads = entry.heads.iter().copied();
        match self {
            Side::Upper => heads.max_by_key(Head::height),
            Side::Lower => heads.min_by_key(Head::height),
        }
    }
}

/// One staff in one measure, its voices sorted into at most two tracks.
struct StaffBar {
    upper: Track,
    lower: Track,
}

impl StaffBar {
    fn new(tracks: Vec<Track>) -> StaffBar {
        let mut tracks = tracks;
        // More than two voices: join those that never sound together.
        while tracks.len() > 2 {
            let pair = (0..tracks.len())
                .flat_map(|a| (a + 1..tracks.len()).map(move |b| (a, b)))
                .filter(|&(a, b)| !tracks[a].overlaps(&tracks[b]))
                // Prefer the two that lie closest together.
                .min_by_key(
                    |&(a, b)| match (tracks[a].mean_height(), tracks[b].mean_height()) {
                        (Some(x), Some(y)) => x.abs_diff(y),
                        _ => u64::MAX,
                    },
                );
            let Some((a, b)) = pair else { break };
            let joined = tracks.remove(b);
            tracks[a].entries.extend(joined.entries);
            tracks[a].entries.sort_by_key(|e| e.start);
        }
        // Still more: keep the outer two. The rest is reported as dropped.
        if tracks.len() > 2 {
            tracks.retain(|t| t.mean_height().is_some());
            tracks.sort_by_key(|t| core::cmp::Reverse(t.mean_height()));
        }
        let mut tracks = tracks.into_iter();
        let first = tracks.next().unwrap_or_default();
        let last = tracks.next_back().unwrap_or_default();
        if first.entries.is_empty() || last.entries.is_empty() || first.is_above(&last) {
            StaffBar {
                upper: first,
                lower: last,
            }
        } else {
            StaffBar {
                upper: last,
                lower: first,
            }
        }
    }

    /// Whether this measure shows two lines: a chord, or two voices that sing
    /// at once. A voice of rests beside a melody is not a second line.
    fn is_double(&self) -> bool {
        let chord = |t: &Track| t.entries.iter().any(|e| e.heads.len() > 1);
        chord(&self.upper) || chord(&self.lower) || self.upper.sung().overlaps(&self.lower.sung())
    }

    /// The same measure on a staff that has one line only: the voice that sings
    /// comes first.
    fn into_single(self) -> StaffBar {
        if self.upper.mean_height().is_none() && self.lower.mean_height().is_some() {
            StaffBar {
                upper: self.lower,
                lower: self.upper,
            }
        } else {
            self
        }
    }

    /// One line of this measure, `length` long. Where the line's own voice is
    /// silent, the other voice's stem belongs to both lines.
    fn line(&self, side: Side, length: u64) -> LineBar {
        let (own, other) = match side {
            Side::Upper => (&self.upper, &self.lower),
            Side::Lower => (&self.lower, &self.upper),
        };
        let mut bar = LineBar::default();
        let mut at = 0;
        for entry in &own.entries {
            // Two notes of one voice at once: the later one is reported as
            // dropped, because no line holds it.
            if entry.start < at || entry.end > length {
                continue;
            }
            bar.fill(other, side, at, entry.start);
            bar.push(entry, side);
            at = entry.end;
        }
        bar.fill(other, side, at, length);
        bar
    }
}

/// One line in one measure.
#[derive(Default)]
struct LineBar {
    items: Vec<Item>,
    /// A single head was taken from the other voice.
    unison: bool,
    /// Nothing was there; a rest was put in.
    gap: bool,
}

impl LineBar {
    fn push(&mut self, entry: &Entry, side: Side) {
        let head = side.head(entry);
        self.items.push(Item {
            start: entry.start,
            ticks: entry.end - entry.start,
            head,
            fermata: entry.fermata,
            beam: entry.beam,
            slurs: entry.slurs(head),
        });
    }

    /// Fill `from..to` with the other voice's stems that lie inside it, and
    /// with rests where there are none.
    fn fill(&mut self, other: &Track, side: Side, from: u64, to: u64) {
        let mut at = from;
        for entry in &other.entries {
            if entry.start >= at && entry.end <= to {
                self.rest(at, entry.start);
                self.push(entry, side);
                self.unison |= entry.heads.len() == 1;
                at = entry.end;
            }
        }
        self.rest(at, to);
    }

    fn rest(&mut self, from: u64, to: u64) {
        if from < to {
            self.gap = true;
            self.items.push(Item {
                start: from,
                ticks: to - from,
                head: None,
                fermata: false,
                beam: None,
                slurs: SlurEnds::default(),
            });
        }
    }
}

/// One event of one line, before ties, slurs and beams are settled.
struct Item {
    start: u64,
    ticks: u64,
    /// `None` for a rest.
    head: Option<Head>,
    fermata: bool,
    beam: Option<Beam>,
    slurs: SlurEnds,
}

/// One line of the score from start to end, with the measure of every item.
#[derive(Default)]
struct Line {
    items: Vec<(usize, Item)>,
}

impl Line {
    /// Which notes share a syllable, from slurs and beams, with every slur that has lost an end removed. Slurs inside a
    /// longer slur change nothing: the longest one is the syllable.
    fn slurs(&self, number: usize, notes: &mut Vec<ImportNote>) -> Vec<SlurFlag> {
        let mut flags = vec![SlurFlag::None; self.items.len()];
        let mut open: Vec<usize> = Vec::new();
        let mut broken: Vec<usize> = Vec::new();
        for (i, (_, item)) in self.items.iter().enumerate() {
            for _ in 0..item.slurs.stops {
                let Some(start) = open.pop() else {
                    broken.push(i);
                    continue;
                };
                if flags[start] == SlurFlag::None {
                    flags[start] = SlurFlag::Start;
                }
                flags[start + 1..=i].fill(SlurFlag::Continue);
            }
            open.extend((0..item.slurs.starts).map(|_| i));
        }
        broken.extend(open);
        broken.sort_unstable();
        notes.extend(broken.into_iter().map(|i| ImportNote {
            measure: Some(self.items[i].0 + 1),
            issue: ImportIssue::SlurDropped { line: number },
        }));
        self.join_beams(&mut flags);
        flags
    }

    /// Vocal music has one beam for each syllable, so the notes of a beam are
    /// one syllable, as if they had a slur. A slur that meets the beam goes on.
    fn join_beams(&self, flags: &mut [SlurFlag]) {
        let mut is_open = false;
        for (i, (_, item)) in self.items.iter().enumerate() {
            if item.beam == Some(Beam::Joined) && is_open {
                if flags[i - 1] == SlurFlag::None {
                    flags[i - 1] = SlurFlag::Start;
                }
                flags[i] = SlurFlag::Continue;
            }
            is_open = item.beam.is_some() && (is_open || item.beam == Some(Beam::Begin));
        }
    }

    /// The finished melody. `number` is the line's place from the top.
    fn melody(
        &self,
        number: usize,
        whole: u64,
        notes: &mut Vec<ImportNote>,
    ) -> Result<Melody, ImportError> {
        let mut events = Vec::with_capacity(self.items.len());
        for (i, (measure, item)) in self.items.iter().enumerate() {
            let dur = Reader::dur(item.ticks, whole).ok_or_else(Reader::too_long)?;
            let Some(head) = item.head else {
                events.push(Event::Rest { dur });
                continue;
            };
            let next = self.items.get(i + 1).and_then(|(_, next)| next.head);
            let tie = head.tie && next.is_some_and(|n| n.pitch == head.pitch);
            if head.tie && !tie {
                notes.push(ImportNote {
                    measure: Some(measure + 1),
                    issue: ImportIssue::TieDropped { line: number },
                });
            }
            events.push(Event::Note {
                pitch: head.pitch,
                dur,
                tie,
                slur: SlurFlag::None,
                fermata: item.fermata,
            });
        }
        for (event, flag) in events.iter_mut().zip(self.slurs(number, notes)) {
            if let Event::Note { slur, .. } = event {
                *slur = flag;
            }
        }
        Ok(Melody::new(vec![Phrase::new(events)]))
    }
}

/// One measure across all parts.
#[derive(Default)]
struct Measure {
    /// The voices of each staff, in the order they first appear.
    staves: BTreeMap<StaffId, Vec<(String, Track)>>,
    /// A new time signature that starts here.
    time: Option<TimeSig>,
    /// Marked in the file as not a full bar.
    implicit: bool,
    /// A new printed line starts here.
    new_system: bool,
    /// A new page starts here.
    new_page: bool,
    /// The clefs that stand in this measure: staff, time, clef.
    clefs: Vec<(StaffId, u64, Clef)>,
}

/// A clef, as the letter on the middle line of its staff: octave × 7 + letter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Clef(i32);

impl Clef {
    /// B4 on the middle line.
    const TREBLE: Clef = Clef(34);
    /// D3 on the middle line.
    const BASS: Clef = Clef(22);

    fn read(node: Node<'_, '_>) -> Option<Clef> {
        let (sign, usual_line) = match MusicXml::text(node, "sign")? {
            "G" => (32, 2),
            "C" => (28, 3),
            "F" => (24, 4),
            _ => return None,
        };
        let line = MusicXml::number(node, "line").unwrap_or(usual_line);
        (1..=5)
            .contains(&line)
            .then_some(Clef(sign + (3 - line) * 2))
    }
}

/// Where one printed line of music is in the source.
struct System {
    page: u32,
    /// Its place on the page, counted from 1.
    place: usize,
    /// Its measures, by index.
    measures: Range<usize>,
}

impl Measure {
    /// How long the measure lasts: up to its last note or rest. A rest that
    /// only says "the whole measure" does not count, unless nothing else is
    /// there; then the time signature decides.
    fn length(&self, bar: Option<u64>) -> u64 {
        let last = |whole_measure| {
            self.staves
                .values()
                .flatten()
                .flat_map(|(_, track)| &track.entries)
                .filter(|e| e.whole_measure == whole_measure)
                .map(|e| e.end)
                .max()
        };
        last(false)
            .or_else(|| last(true).map(|rest| bar.unwrap_or(rest)))
            .unwrap_or(0)
    }

    /// The staff's voices, with whole-measure rests cut to `length`.
    fn staff_bar(&self, staff: StaffId, length: u64) -> StaffBar {
        let voices = self.staves.get(&staff).into_iter().flatten();
        StaffBar::new(
            voices
                .map(|(_, track)| {
                    let mut track = track.clone();
                    for entry in &mut track.entries {
                        if entry.whole_measure {
                            entry.start = 0;
                            entry.end = length;
                        }
                    }
                    track.entries.retain(|e| e.start < e.end);
                    track.entries.sort_by_key(|e| e.start);
                    track
                })
                .filter(|track| !track.entries.is_empty())
                .collect(),
        )
    }
}

/// A key signature on the staves of one part.
struct KeySign {
    part: usize,
    /// Measure, and time in it.
    at: (usize, u64),
    fifths: i8,
    key: Key,
}

/// One staff of a printed line, or the two staves of its piano.
#[derive(Clone, Default)]
struct PageStaff<'a, 'i> {
    /// Its measures. None when homr found fewer lines here than elsewhere.
    measures: Vec<Node<'a, 'i>>,
    /// What the lines before say about it.
    divisions: u32,
    key: Option<Node<'a, 'i>>,
    time: Option<Node<'a, 'i>>,
    /// The letter of its clef.
    sign: Option<&'a str>,
    /// Two staves with a brace: a piano or an organ.
    is_piano: bool,
}

impl<'a, 'i> PageStaff<'a, 'i> {
    /// The printed lines of a part.
    fn all(part: Node<'a, 'i>) -> Vec<PageStaff<'a, 'i>> {
        let mut lines: Vec<PageStaff<'a, 'i>> = Vec::new();
        let mut next = PageStaff {
            divisions: 1,
            ..PageStaff::default()
        };
        for measure in part.children().filter(|n| n.has_tag_name("measure")) {
            let is_new = MusicXml::child(measure, "print").is_some_and(|print| {
                ["new-system", "new-page"]
                    .iter()
                    .any(|what| print.attribute(*what) == Some("yes"))
            });
            if is_new || lines.is_empty() {
                lines.push(next.clone());
            }
            for attributes in measure.children().filter(|n| n.has_tag_name("attributes")) {
                if let Some(d) = MusicXml::number(attributes, "divisions") {
                    next.divisions = d;
                }
                next.key = MusicXml::child(attributes, "key").or(next.key);
                next.time = MusicXml::child(attributes, "time").or(next.time);
                let clef = MusicXml::child(attributes, "clef");
                next.sign = clef.and_then(|c| MusicXml::text(c, "sign")).or(next.sign);
            }
            if let Some(line) = lines.last_mut() {
                if line.measures.is_empty() {
                    line.sign = next.sign;
                }
                line.measures.push(measure);
                line.is_piano |= measure
                    .children()
                    .any(|n| MusicXml::text(n, "staff") == Some("2"));
            }
        }
        lines
    }

    fn sings(&self) -> bool {
        let mut nodes = self.measures.iter().flat_map(Node::descendants);
        nodes.any(|n| n.has_tag_name("pitch"))
    }

    /// Whether its first measure has a sign of this kind of its own.
    fn starts_with(&self, tag: &str) -> bool {
        self.measures.first().is_some_and(|measure| {
            measure
                .children()
                .filter(|n| n.has_tag_name("attributes"))
                .any(|n| MusicXml::child(n, tag).is_some())
        })
    }
}

/// Where a staff of the page goes in the hymn.
#[derive(Clone, Copy)]
struct Seat {
    /// The hymn's staff, counted from 0.
    part: usize,
    /// Which way the stems point when two printed staves share this one: up for
    /// the upper voice. Else they point as printed.
    stems_up: Option<bool>,
    /// A tenor on a treble staff: it sounds an octave lower than it is written.
    is_octave_lower: bool,
}

/// A printed line of a page that has a file of its own.
struct PageLine<'a, 'i> {
    staves: Vec<PageStaff<'a, 'i>>,
    /// Which parts of the file it comes from.
    group: usize,
}

impl<'a, 'i> PageLine<'a, 'i> {
    /// The lines of a page, from top to bottom.
    fn all(root: Node<'a, 'i>) -> Vec<PageLine<'a, 'i>> {
        let parts: Vec<_> = root
            .children()
            .filter(|n| n.has_tag_name("part"))
            .map(PageStaff::all)
            .collect();
        // Treble, bass, treble, bass: not four voices, but pairs that homr could
        // not put together.
        let are_pairs = parts.len() > 2
            && parts.len().is_multiple_of(2)
            && parts.iter().enumerate().all(|(i, part)| {
                let sign = part.first().and_then(|staff| staff.sign);
                sign == Some(if i % 2 == 0 { "G" } else { "F" })
            });
        let size = if are_pairs { 2 } else { parts.len().max(1) };
        let mut lines = Vec::new();
        for (group, parts) in parts.chunks(size).enumerate() {
            let count = parts.iter().map(Vec::len).max().unwrap_or(0);
            lines.extend((0..count).map(|i| {
                PageLine {
                    staves: parts
                        .iter()
                        .map(|part| part.get(i).cloned().unwrap_or_default())
                        .collect(),
                    group,
                }
            }));
        }
        if lines.iter().any(PageLine::has_piano) {
            return Self::regroup(lines, parts.len() == 1);
        }
        if are_pairs && lines.iter().all(|line| line.height().is_some()) {
            lines.sort_by_cached_key(PageLine::height);
        }
        lines
    }

    fn has_piano(&self) -> bool {
        self.staves.iter().any(|staff| staff.is_piano)
    }

    /// Cut a page with a piano into lines again. The piano is the lowest of its
    /// line, and a bass staff is the lowest that sings. `is_one_part` is true
    /// when homr took all staves of the page for one part, line after line.
    fn regroup(lines: Vec<PageLine<'a, 'i>>, is_one_part: bool) -> Vec<PageLine<'a, 'i>> {
        let mut cut: Vec<PageLine<'a, 'i>> = Vec::new();
        let mut is_open = false;
        for line in lines {
            is_open &= is_one_part;
            for staff in line.staves {
                if staff.measures.is_empty() {
                    continue;
                }
                let above = cut.last().and_then(|line| line.staves.last());
                let is_below_bass = !staff.is_piano
                    && staff.sign == Some("G")
                    && above.is_some_and(|above| above.sign == Some("F"));
                let is_last = staff.is_piano;
                match cut.last_mut() {
                    Some(line) if is_open && !is_below_bass => line.staves.push(staff),
                    _ => cut.push(PageLine {
                        staves: vec![staff],
                        group: line.group,
                    }),
                }
                is_open = !is_last;
            }
        }
        cut
    }

    /// Take away what is not sung.
    fn leave_out_piano(&mut self) {
        let signs: Vec<_> = self.staves.iter().map(|staff| staff.sign).collect();
        if !self.has_piano() && signs == [Some("G"), Some("G"), Some("F")] {
            // A solo whose piano has no brace.
            self.staves.truncate(1);
        }
        self.staves.retain(|staff| !staff.is_piano);
    }

    /// Where the staves go in a hymn that has a piano. Such a hymn changes
    /// between a solo, a choir on two staves and one on four, so it gets two
    /// staves at most: high voices and low voices.
    fn seats(&self, is_solo: bool) -> Vec<Seat> {
        let count = self.staves.len();
        let part = |i: usize| match count {
            _ if is_solo => 0,
            1 => usize::from(self.staves[i].sign == Some("F")),
            _ => i * 2 / count,
        };
        (0..count)
            .map(|i| {
                let shares = |other: Option<usize>| {
                    other.is_some_and(|other| other < count && part(other) == part(i))
                };
                let is_treble = self.staves[i].sign == Some("G");
                Seat {
                    part: part(i),
                    is_octave_lower: count > 3 && part(i) == 1 && is_treble,
                    stems_up: if shares(i.checked_sub(1)) {
                        Some(false)
                    } else {
                        shares(Some(i + 1)).then_some(true)
                    },
                }
            })
            .collect()
    }

    /// The middle one of the heights that homr writes beside the notes, as
    /// `<!-- imgpos: 286, 240 -->`: some are far off.
    fn height(&self) -> Option<i64> {
        let mut heights: Vec<i64> = self
            .staves
            .iter()
            .flat_map(|staff| &staff.measures)
            .flat_map(|measure| measure.descendants())
            .filter(Node::is_comment)
            .filter_map(|n| {
                let (_, place) = n.text()?.split_once("imgpos:")?;
                place.split_once(',')?.1.trim().parse().ok()
            })
            .collect();
        heights.sort_unstable();
        heights.get(heights.len() / 2).copied()
    }
}

/// Everything read from the file. Time is counted in ticks, `whole` to a whole
/// note, fine enough for every `<divisions>` in the file.
struct Reader {
    whole: u64,
    measures: Vec<Measure>,
    /// Page and place on the page of every printed line, where the file has a
    /// list of them or the pages came one by one.
    places: Vec<(u32, usize)>,
    key: Option<Key>,
    /// The hymn's key signature as sharps, or as flats below zero.
    fifths: i8,
    /// Every key signature, part by part.
    keys: Vec<KeySign>,
    /// Some key signatures were read wrong, so notes under a key signature that
    /// is not the hymn's have the wrong sharps and flats.
    misread_keys: bool,
    time: Option<TimeSig>,
    notes: Vec<ImportNote>,
}

impl Reader {
    /// The beat units a tick grid must be able to express, besides the notes.
    const FINEST_BEAT: u64 = 128;

    fn new(roots: &[Node<'_, '_>]) -> Result<Reader, ImportError> {
        let mut reader = Reader {
            whole: Self::grid(roots)?,
            measures: Vec::new(),
            places: Vec::new(),
            key: None,
            fifths: 0,
            keys: Vec::new(),
            misread_keys: false,
            time: None,
            notes: Vec::new(),
        };
        let mut nodes = roots.iter().flat_map(Node::descendants);
        if nodes.any(|n| n.has_tag_name("lyric")) {
            reader.note(None, ImportIssue::LyricsIgnored);
        }
        Ok(reader)
    }

    fn read(root: Node<'_, '_>) -> Result<Reader, ImportError> {
        let mut reader = Self::new(&[root])?;
        reader.places = Self::places(root);
        for (part, node) in root
            .children()
            .filter(|n| n.has_tag_name("part"))
            .enumerate()
        {
            reader.part(part, node);
        }
        Ok(reader)
    }

    /// Read pages that are a file each, with their numbers.
    fn read_pages(pages: &[(u32, Node<'_, '_>)]) -> Result<Reader, ImportError> {
        let roots: Vec<_> = pages.iter().map(|(_, root)| *root).collect();
        let mut reader = Self::new(&roots)?;
        let mut pages: Vec<_> = pages
            .iter()
            .map(|(page, root)| (*page, PageLine::all(*root)))
            .collect();
        if pages
            .iter()
            .flat_map(|(_, lines)| lines)
            .any(PageLine::has_piano)
        {
            reader.note(None, ImportIssue::AccompanimentLeftOut);
            let lines = pages.iter_mut().flat_map(|(_, lines)| lines);
            lines.for_each(PageLine::leave_out_piano);
            reader.accompanied(&pages);
        } else {
            reader.unaccompanied(&pages);
        }
        Ok(reader)
    }

    /// Read a hymn whose printed lines all have the same staves.
    fn unaccompanied(&mut self, pages: &[(u32, Vec<PageLine<'_, '_>>)]) {
        let mut staves = None;
        for (page, lines) in pages {
            let Some(count) = lines.first().map(|line| line.staves.len()) else {
                continue;
            };
            if *staves.get_or_insert(count) != count {
                self.note(None, ImportIssue::PageLeftOut { page: *page });
                continue;
            }
            let seats: Vec<_> = (0..count)
                .map(|part| Seat {
                    part,
                    stems_up: None,
                    is_octave_lower: false,
                })
                .collect();
            let mut group = None;
            for (place, line) in (1..).zip(lines) {
                self.line(line, &seats, count, group == Some(line.group));
                self.places.push((*page, place));
                group = Some(line.group);
            }
        }
    }

    /// Read a hymn with a piano, which is taken away already.
    fn accompanied(&mut self, pages: &[(u32, Vec<PageLine<'_, '_>>)]) {
        let is_solo = pages
            .iter()
            .flat_map(|(_, lines)| lines)
            .all(|line| line.staves.len() < 2);
        for (page, lines) in pages {
            for (place, line) in (1..).zip(lines) {
                if line.staves.iter().any(PageStaff::sings) {
                    let count = if is_solo { 1 } else { 2 };
                    self.line(line, &line.seats(is_solo), count, false);
                    self.places.push((*page, place));
                } else {
                    let (page, line) = (*page, place);
                    self.note(None, ImportIssue::UnsungLineLeftOut { page, line });
                }
            }
        }
    }

    /// Add a printed line after the last measure. All its staves start there,
    /// also when one had too few bars before. The hymn has `count` staves; those
    /// that this line does not have are silent. `goes_on` is true when the line
    /// before comes from the same parts, so that its signs still hold.
    fn line(&mut self, line: &PageLine<'_, '_>, seats: &[Seat], count: usize, goes_on: bool) {
        let start = self.measures.len();
        let length = line.staves.iter().map(|s| s.measures.len()).max();
        let end = start + length.unwrap_or(0);
        self.measures.resize_with(end, Measure::default);
        // The top staff tells the time for all.
        if let Some(staff) = line.staves.first().filter(|_| !goes_on) {
            self.time_before(staff, start);
        }
        for (staff, seat) in line.staves.iter().zip(seats) {
            if !goes_on {
                self.key_before(staff, seat.part, start);
            }
            let mut divisions = staff.divisions;
            for (index, node) in (start..).zip(&staff.measures) {
                self.measures[index].implicit |= node.attribute("implicit") == Some("yes");
                self.measure(*seat, index, *node, &mut divisions);
            }
        }
        // Bars stand above each other only if all staves have the same number.
        let mut staves: Vec<Vec<usize>> = vec![seats.iter().map(|seat| seat.part).collect()];
        if line.staves.iter().any(|s| s.measures.len() != end - start) {
            staves = (0..count).map(|part| vec![part]).collect();
        }
        for index in start..end {
            for parts in &staves {
                self.repair_lengths(index, parts);
            }
        }
        for part in (0..count).filter(|part| seats.iter().all(|seat| seat.part != *part)) {
            // The key changes for the silent staves too.
            if let Some(staff) = line.staves.first() {
                self.key_before(staff, part, start);
                for (index, node) in (start..).zip(&staff.measures) {
                    let keys = node.descendants().filter(|n| n.has_tag_name("key"));
                    keys.for_each(|key| self.key(part, (index, 0), key));
                }
            }
            for measure in &mut self.measures[start..end] {
                let rest = Entry {
                    start: 0,
                    end: 0,
                    heads: Vec::new(),
                    whole_measure: true,
                    stem_up: None,
                    fermata: false,
                    beam: None,
                };
                let track = Track {
                    entries: vec![rest],
                };
                measure
                    .staves
                    .insert((part, 1), vec![(String::new(), track)]);
            }
        }
        if let Some(first) = self.measures.get_mut(start) {
            first.new_system = true;
        }
    }

    /// Give the notes of a measure lengths that fit together, on the staves of
    /// these parts.
    fn repair_lengths(&mut self, index: usize, parts: &[usize]) {
        let Some(time) = self.measures[..=index].iter().rev().find_map(|m| m.time) else {
            return;
        };
        let rhythm = Rhythm {
            whole: self.whole,
            bar: u64::from(time.beats) * (self.whole / u64::from(time.unit)),
        };
        let mut tracks: Vec<(usize, &mut Track)> = self.measures[index]
            .staves
            .iter_mut()
            .filter(|((part, _), _)| parts.contains(part))
            .flat_map(|((part, _), voices)| voices.iter_mut().map(|(_, track)| (*part, track)))
            .collect();
        let voices: Vec<BeatLine> = tracks
            .iter()
            .map(|(staff, track)| BeatLine {
                staff: *staff,
                beats: track.beats(),
            })
            .collect();
        if let Some(places) = rhythm.repair(&voices) {
            for ((_, track), places) in tracks.iter_mut().zip(places) {
                track.move_to(&places);
            }
            self.note(Some(index), ImportIssue::LengthsAssumed);
        }
    }

    /// Put the key signature that holds for a printed staff at its start, unless
    /// it holds there already or the staff has its own.
    fn key_before(&mut self, staff: &PageStaff<'_, '_>, part: usize, start: usize) {
        if let Some(key) = staff.key.filter(|_| !staff.starts_with("key")) {
            let last = self.keys.iter().rev().find(|k| k.part == part);
            if last.map(|k| k.fifths) != MusicXml::number(key, "fifths") {
                self.key(part, (start, 0), key);
            }
        }
    }

    /// The same for the time signature.
    fn time_before(&mut self, staff: &PageStaff<'_, '_>, start: usize) {
        if let Some(time) = staff.time.filter(|_| !staff.starts_with("time")) {
            let last = self.measures.iter().rev().find_map(|m| m.time);
            let last = last.map(|t| (t.beats, t.unit));
            let new = MusicXml::number(time, "beats").zip(MusicXml::number(time, "beat-type"));
            if last != new {
                self.time(start, time);
            }
        }
    }

    /// Ticks per whole note: the smallest grid that fits every `<divisions>`.
    fn grid(roots: &[Node<'_, '_>]) -> Result<u64, ImportError> {
        let mut whole = Self::FINEST_BEAT;
        for node in roots
            .iter()
            .flat_map(Node::descendants)
            .filter(|n| n.has_tag_name("divisions"))
        {
            let per_whole = node
                .text()
                .and_then(|t| t.trim().parse::<u32>().ok())
                .filter(|d| *d > 0)
                .map(|d| u64::from(d) * 4);
            let next = per_whole.and_then(|p| (whole / Self::gcd(whole, p)).checked_mul(p));
            match next.filter(|w| *w <= u64::from(u32::MAX)) {
                Some(w) => whole = w,
                None => {
                    let pos = node.document().text_pos_at(node.range().start);
                    return Err(ImportError::new(
                        "divisions is not a usable whole number",
                        Some((pos.row as usize, pos.col as usize)),
                    ));
                }
            }
        }
        Ok(whole)
    }

    fn gcd(mut a: u64, mut b: u64) -> u64 {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    }

    /// `ticks` as an exact duration, or `None` when it does not fit.
    fn dur(ticks: u64, whole: u64) -> Option<Dur> {
        let g = Self::gcd(ticks, whole).max(1);
        Dur::new(
            u32::try_from(ticks / g).ok()?,
            u32::try_from(whole / g).ok()?,
        )
    }

    fn too_long() -> ImportError {
        ImportError::new("the music is too long to count", None)
    }

    fn note(&mut self, measure: Option<usize>, issue: ImportIssue) {
        self.notes.push(ImportNote {
            measure: measure.map(|m| m + 1),
            issue,
        });
    }

    fn part(&mut self, part: usize, node: Node<'_, '_>) {
        // `<divisions>` lasts until the next one, also over page breaks.
        let mut divisions = 1;
        for (index, node) in node
            .children()
            .filter(|n| n.has_tag_name("measure"))
            .enumerate()
        {
            if self.measures.len() <= index {
                self.measures.push(Measure::default());
            }
            self.measures[index].implicit |= node.attribute("implicit") == Some("yes");
            let seat = Seat {
                part,
                stems_up: None,
                is_octave_lower: false,
            };
            self.measure(seat, index, node, &mut divisions);
        }
    }

    fn measure(&mut self, seat: Seat, index: usize, node: Node<'_, '_>, divisions: &mut u32) {
        let mut now: u64 = 0;
        // Where the stem of the last note starts, for `<chord/>` heads.
        let mut stem: u64 = 0;
        for child in node.children().filter(Node::is_element) {
            // Exact: the grid is a multiple of every `<divisions>` times four.
            let tick = self.whole / (u64::from(*divisions) * 4);
            let ticks = MusicXml::number::<u32>(child, "duration")
                .filter(|d| *d > 0)
                .map(|d| u64::from(d) * tick);
            match child.tag_name().name() {
                "attributes" => {
                    if let Some(d) = MusicXml::number(child, "divisions") {
                        *divisions = d;
                    }
                    self.attributes(seat.part, (index, now), child);
                    for clef in child.children().filter(|n| n.has_tag_name("clef")) {
                        let staff = clef.attribute("number").and_then(|n| n.parse().ok());
                        if let Some(clef) = Clef::read(clef) {
                            let staff = (seat.part, staff.unwrap_or(1));
                            self.measures[index].clefs.push((staff, now, clef));
                        }
                    }
                }
                "print" => {
                    let new = |what| child.attribute(what) == Some("yes");
                    let measure = &mut self.measures[index];
                    measure.new_page |= new("new-page");
                    measure.new_system |= new("new-system") || new("new-page");
                }
                "backup" => now = now.saturating_sub(ticks.unwrap_or(0)),
                "forward" => now = now.saturating_add(ticks.unwrap_or(0)),
                "barline" => {
                    if ["repeat", "ending"]
                        .iter()
                        .any(|tag| MusicXml::child(child, tag).is_some())
                    {
                        self.note(Some(index), ImportIssue::RepeatIgnored);
                    }
                }
                "note" => {
                    let is_chord = MusicXml::child(child, "chord").is_some();
                    let is_grace = MusicXml::child(child, "grace").is_some();
                    let Some(ticks) = ticks.filter(|_| !is_grace) else {
                        self.note(
                            Some(index),
                            if is_grace {
                                ImportIssue::SmallNoteDropped
                            } else {
                                ImportIssue::NoteUnreadable
                            },
                        );
                        continue;
                    };
                    if !is_chord {
                        stem = now;
                        now = now.saturating_add(ticks);
                    }
                    self.stem(seat, index, child, (stem, stem.saturating_add(ticks)));
                }
                _ => {}
            }
        }
    }

    /// Put one `<note>` on the grid.
    fn stem(&mut self, seat: Seat, index: usize, node: Node<'_, '_>, (start, end): (u64, u64)) {
        if node.attribute("print-object") == Some("no") {
            return; // A filler, not on the page.
        }
        if MusicXml::child(node, "cue").is_some() {
            return self.note(Some(index), ImportIssue::SmallNoteDropped);
        }
        let rest = MusicXml::child(node, "rest");
        let marks = |tag: &'static str| {
            node.children()
                .filter(|n| n.has_tag_name("notations"))
                .flat_map(|n| n.children())
                .filter(move |n| n.has_tag_name(tag))
        };
        let slurs = |kind| {
            marks("slur")
                .filter(|s| s.attribute("type") == Some(kind))
                .count()
        };
        let head = match (rest, Self::pitch(node)) {
            (Some(_), _) => None,
            (None, Some(pitch)) => Some(Head {
                pitch: Pitch {
                    octave: pitch.octave - i8::from(seat.is_octave_lower),
                    ..pitch
                },
                accidental: MusicXml::text(node, "accidental").and_then(Self::accidental),
                tie: Self::starts_tie(node),
                slurs: SlurEnds {
                    starts: slurs("start"),
                    stops: slurs("stop"),
                },
            }),
            (None, None) => return self.note(Some(index), ImportIssue::NoteUnreadable),
        };
        let entry = Entry {
            start,
            end,
            heads: head.into_iter().collect(),
            whole_measure: rest.is_some_and(|r| r.attribute("measure") == Some("yes")),
            stem_up: seat.stems_up.or(match MusicXml::text(node, "stem") {
                Some("up") => Some(true),
                Some("down") => Some(false),
                _ => None,
            }),
            fermata: marks("fermata").next().is_some(),
            beam: Beam::of(node),
        };

        let staff = (seat.part, MusicXml::number(node, "staff").unwrap_or(1));
        let mut voice = MusicXml::text(node, "voice").unwrap_or("1").to_owned();
        if seat.stems_up == Some(false) {
            // The staff above has voices with the same numbers.
            voice.push_str(" lower");
        }
        let voices = self.measures[index].staves.entry(staff).or_default();
        let at = voices
            .iter()
            .position(|(name, _)| *name == voice)
            .unwrap_or_else(|| {
                voices.push((voice, Track::default()));
                voices.len() - 1
            });
        let entries = &mut voices[at].1.entries;
        // A further head on the same stem?
        match entries.last_mut() {
            Some(last)
                if MusicXml::child(node, "chord").is_some()
                    && (last.start, last.end) == (start, end) =>
            {
                last.heads.extend(entry.heads);
                last.fermata |= entry.fermata;
                last.beam = last.beam.or(entry.beam);
            }
            _ => entries.push(entry),
        }
    }

    fn pitch(note: Node<'_, '_>) -> Option<Pitch> {
        let node = MusicXml::child(note, "pitch")?;
        let step = match MusicXml::text(node, "step")? {
            "C" => Step::C,
            "D" => Step::D,
            "E" => Step::E,
            "F" => Step::F,
            "G" => Step::G,
            "A" => Step::A,
            "B" => Step::B,
            _ => return None,
        };
        let alter = match MusicXml::text(node, "alter") {
            None => 0,
            Some(alter) => alter.parse().ok().filter(|a| (-2..=2).contains(a))?,
        };
        let octave = MusicXml::number(node, "octave").filter(|o| (0..=9).contains(o))?;
        Some(Pitch {
            step,
            alter,
            octave,
        })
    }

    /// The sound element `<tie>`, or its picture `<tied>`.
    fn starts_tie(note: Node<'_, '_>) -> bool {
        note.children()
            .chain(
                note.children()
                    .filter(|n| n.has_tag_name("notations"))
                    .flat_map(|n| n.children()),
            )
            .filter(|n| n.has_tag_name("tie") || n.has_tag_name("tied"))
            .any(|n| n.attribute("type") == Some("start"))
    }

    fn attributes(&mut self, part: usize, at: (usize, u64), node: Node<'_, '_>) {
        let index = at.0;
        for child in node.children().filter(Node::is_element) {
            match child.tag_name().name() {
                "key" => self.key(part, at, child),
                "time" => self.time(index, child),
                "transpose" => self.note(Some(index), ImportIssue::TransposingPart),
                _ => {}
            }
        }
    }

    fn key(&mut self, part: usize, at: (usize, u64), node: Node<'_, '_>) {
        let index = at.0;
        let Some(fifths) = MusicXml::number::<i8>(node, "fifths").filter(|f| (-7..=7).contains(f))
        else {
            return self.note(Some(index), ImportIssue::KeyUnreadable);
        };
        let named = match MusicXml::text(node, "mode") {
            Some("major") => Some(Mode::Major),
            Some("minor") => Some(Mode::Minor),
            _ => None,
        };
        let mode = named.unwrap_or(Mode::Major);
        // Places on the line of fifths from F: the letters repeat every seven,
        // one sharp higher each time. A minor tonic lies three places further.
        let place = fifths + 1 + if mode == Mode::Minor { 3 } else { 0 };
        let key = Key {
            tonic: PitchClass {
                step: Step::from_index(place.rem_euclid(7) * 4 + 3),
                alter: place.div_euclid(7),
            },
            mode,
        };
        self.keys.push(KeySign {
            part,
            at,
            fifths,
            key,
        });
        match self.key {
            None => {
                self.key = Some(key);
                self.fifths = fifths;
                if named.is_none() {
                    self.note(Some(index), ImportIssue::ModeAssumed);
                }
            }
            Some(first) if first != key => self.note(Some(index), ImportIssue::KeyConflict),
            Some(_) => {}
        }
    }

    fn time(&mut self, index: usize, node: Node<'_, '_>) {
        let one_pair = node
            .children()
            .filter(|n| n.has_tag_name("beats"))
            .take(2)
            .count()
            == 1;
        let beats = MusicXml::number::<u8>(node, "beats").filter(|b| *b > 0 && one_pair);
        let unit = MusicXml::number::<u8>(node, "beat-type").filter(|u| u.is_power_of_two());
        let (Some(beats), Some(unit)) = (beats, unit) else {
            return self.note(Some(index), ImportIssue::TimeUnreadable);
        };
        let found = TimeSig { beats, unit };
        self.measures[index].time.get_or_insert(found);
        match self.time {
            None => self.time = Some(found),
            Some(first) if first != found => {
                self.note(Some(index), ImportIssue::TimeConflict { found });
            }
            Some(_) => {}
        }
    }

    /// Audiveris lists the sheets of the scan and the lines it took from each:
    /// `<miscellaneous-field name="source-sheet-2">1 2 3</miscellaneous-field>`.
    fn places(root: Node<'_, '_>) -> Vec<(u32, usize)> {
        let mut places = Vec::new();
        for field in root
            .descendants()
            .filter(|n| n.has_tag_name("miscellaneous-field"))
        {
            let sheet = field
                .attribute("name")
                .and_then(|name| name.strip_prefix("source-sheet-")?.parse().ok());
            let lines = field.text().unwrap_or("").split_whitespace();
            if let Some(sheet) = sheet {
                places.extend(lines.filter_map(|n| Some((sheet, n.parse().ok()?))));
            }
        }
        places
    }

    /// The printed lines. Their places come from the file's own list if it fits,
    /// else they are counted.
    fn systems(&self) -> Vec<System> {
        let starts: Vec<usize> = (0..self.measures.len())
            .filter(|&i| i == 0 || self.measures[i].new_system)
            .collect();
        let (mut page, mut place) = (1, 0);
        starts
            .iter()
            .enumerate()
            .map(|(i, &start)| {
                place += 1;
                if start > 0 && self.measures[start].new_page {
                    (page, place) = (page + 1, 1);
                }
                let listed = self
                    .places
                    .get(i)
                    .filter(|_| self.places.len() == starts.len());
                let (page, place) = listed.copied().unwrap_or((page, place));
                System {
                    page,
                    place,
                    measures: start..starts.get(i + 1).copied().unwrap_or(self.measures.len()),
                }
            })
            .collect()
    }

    /// Every staff of the file, from the top.
    fn staves(&self) -> Vec<StaffId> {
        self.measures
            .iter()
            .flat_map(|m| m.staves.keys().copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Find the hymn's key when the staves do not have the same key signatures.
    /// Worn sharps and flats get lost, but none are made up, so the signature
    /// with the most of them is the right one. Key changes that every staff has
    /// are real and stay.
    fn settle_key(&mut self) {
        let mut parts: Vec<(usize, usize)> = Vec::new(); // Part, its first staff.
        for (line, (part, _)) in self.staves().into_iter().enumerate() {
            if parts.last().is_none_or(|(last, _)| *last != part) {
                parts.push((part, line + 1));
            }
        }
        // The changes of key in each part. No signature is the same as C major.
        let changes: Vec<Vec<((usize, u64), i8)>> = parts
            .iter()
            .map(|&(part, _)| {
                let mut signs = vec![((0, 0), 0)];
                for sign in self.keys.iter().filter(|k| k.part == part) {
                    if sign.at == (0, 0) {
                        signs[0].1 = sign.fifths;
                    } else {
                        signs.push((sign.at, sign.fifths));
                    }
                }
                signs.dedup_by_key(|(_, fifths)| *fifths);
                signs
            })
            .collect();
        let transposing = |n: &ImportNote| n.issue == ImportIssue::TransposingPart;
        if changes.windows(2).all(|two| two[0] == two[1]) || self.notes.iter().any(transposing) {
            return;
        }
        // The first of the longest ones.
        let longest = self.keys.iter().rev().max_by_key(|k| k.fifths.abs());
        let Some((fifths, key)) = longest.map(|k| (k.fifths, k.key)) else {
            return;
        };
        self.fifths = fifths;
        self.key = Some(key);
        self.misread_keys = true;
        self.notes.retain(|n| n.issue != ImportIssue::KeyConflict);
        for ((_, staff), signs) in parts.into_iter().zip(changes) {
            for ((index, _), _) in signs.into_iter().filter(|(_, f)| *f != fifths) {
                self.note(Some(index), ImportIssue::KeyAssumed { staff });
            }
        }
    }

    /// Rename the notes that were read under no clef or under an unlikely one.
    /// A hymn has a treble clef on its top staff and a bass clef on its lowest.
    /// Old forms of the bass clef are easily missed, or taken for a C clef.
    fn assume_clefs(&mut self, missing: &[MissingClef]) {
        let staves = self.staves();
        let systems = self.systems();
        // The lines without a clef: staff, first measure.
        let mut bare: HashSet<(usize, usize)> = HashSet::new();
        for &MissingClef { page, staff } in missing {
            let found = staff.checked_sub(1).filter(|_| !staves.is_empty());
            let found = found.and_then(|at| {
                let place = at / staves.len() + 1;
                let system = systems
                    .iter()
                    .find(|s| (s.page, s.place) == (page, place))?;
                Some((at % staves.len(), system.measures.start))
            });
            match found {
                Some(line) => {
                    bare.insert(line);
                }
                None => self.note(None, ImportIssue::ClefUnplaced { page, staff }),
            }
        }
        for (line, &staff) in staves.iter().enumerate() {
            let lowest = line > 0 && line + 1 == staves.len();
            let likely = if lowest { Clef::BASS } else { Clef::TREBLE };
            // An inner staff can have any clef.
            let is_odd =
                |clef| (lowest || line == 0) && ![Clef::TREBLE, Clef::BASS].contains(&clef);
            let mut written: Option<Clef> = None;
            for system in &systems {
                let start = system.measures.start;
                let is_bare = bare.contains(&(line, start));
                // The clef that the notes were read with, if it is wrong.
                let mut wrong = if is_bare {
                    Some(Clef::TREBLE)
                } else {
                    written.filter(|clef| is_odd(*clef))
                };
                let mut assumed = is_bare || wrong.is_some();
                for index in system.measures.clone() {
                    let mut clefs: Vec<(u64, Clef)> = self.measures[index]
                        .clefs
                        .iter()
                        .filter(|(id, ..)| *id == staff)
                        .map(|(_, at, clef)| (*at, *clef))
                        .collect();
                    clefs.sort_by_key(|(at, _)| *at);
                    let mut from = 0;
                    let mut parts = Vec::new();
                    for (at, clef) in clefs {
                        parts.push((from..at, wrong));
                        from = at;
                        written = Some(clef);
                        wrong = written.filter(|clef| is_odd(*clef));
                        assumed |= wrong.is_some();
                    }
                    parts.push((from..u64::MAX, wrong));
                    self.rename(index, staff, &parts, likely);
                }
                if assumed {
                    let issue = ImportIssue::ClefAssumed {
                        staff: line + 1,
                        bass: lowest,
                    };
                    self.note(Some(start), issue);
                }
            }
        }
    }

    /// Rename the notes of one staff in one measure to the `likely` clef.
    /// `parts` are stretches of time with the wrong clef they were read with, if
    /// it is wrong. The sharps and flats of a renamed note follow its new letter:
    /// its own sign, else the last one before it in the measure, else the key.
    /// Notes under a misread key signature get theirs in the same way.
    fn rename(
        &mut self,
        index: usize,
        staff: StaffId,
        parts: &[(Range<u64>, Option<Clef>)],
        likely: Clef,
    ) {
        let fifths = self.fifths;
        let keys = &self.keys;
        let misread_keys = self.misread_keys;
        let has_wrong_key = |start: u64| {
            let before = |k: &&KeySign| k.part == staff.0 && k.at <= (index, start);
            misread_keys && keys.iter().rfind(before).map_or(0, |k| k.fifths) != fifths
        };
        let voices = self.measures[index].staves.get_mut(&staff);
        let mut heads: Vec<(u64, &mut Head)> = voices
            .into_iter()
            .flatten()
            .flat_map(|(_, track)| &mut track.entries)
            .flat_map(|e| e.heads.iter_mut().map(|h| (e.start, h)))
            .collect();
        // A sign counts for both voices, so those of one moment come first.
        heads.sort_by_key(|(start, head)| (*start, head.accidental.is_none()));
        let mut signs: HashMap<i32, i8> = HashMap::new();
        for (start, head) in heads {
            let wrong = parts
                .iter()
                .find(|(part, _)| part.contains(&start))
                .and_then(|(_, clef)| *clef);
            let read = i32::from(head.pitch.octave) * 7 + i32::from(head.pitch.step.index());
            let place = read + wrong.map_or(0, |clef| likely.0 - clef.0);
            if let Some(sign) = head.accidental {
                signs.insert(place, sign);
            }
            if wrong.is_none() && !has_wrong_key(start) {
                continue;
            }
            // Below the range of any staff: leave the note as it was read.
            let (Ok(octave), Ok(step)) = (
                i8::try_from(place.div_euclid(7)),
                i8::try_from(place.rem_euclid(7)),
            ) else {
                continue;
            };
            if octave < 0 {
                continue;
            }
            let step = Step::from_index(step);
            let alter = signs
                .get(&place)
                .copied()
                .unwrap_or_else(|| Self::key_alter(fifths, step));
            head.pitch = Pitch {
                step,
                alter,
                octave,
            };
        }
    }

    /// What a key signature does to a letter. Sharps come in the order F C G D A
    /// E B, flats the other way round.
    fn key_alter(fifths: i8, step: Step) -> i8 {
        // F is 0, C is 1, … B is 6: each fifth is four letters up.
        let order = (step.index() * 2 + 1).rem_euclid(7);
        if fifths > order {
            1
        } else if fifths < order - 6 {
            -1
        } else {
            0
        }
    }

    fn accidental(name: &str) -> Option<i8> {
        match name {
            "sharp" => Some(1),
            "natural" => Some(0),
            "flat" => Some(-1),
            "double-sharp" | "sharp-sharp" => Some(2),
            "flat-flat" => Some(-2),
            _ => None,
        }
    }

    /// Every measure's length, next to the full bar that its time signature asks
    /// for.
    fn lengths(&self) -> Vec<(u64, Option<u64>)> {
        let mut bar = None;
        self.measures
            .iter()
            .map(|measure| {
                if let Some(time) = measure.time {
                    // Exact: the unit is a power of two up to 128.
                    bar = Some(u64::from(time.beats) * (self.whole / u64::from(time.unit)));
                }
                (measure.length(bar), bar)
            })
            .collect()
    }

    /// Whether two short measures make one full bar.
    fn add_up(a: u64, b: u64, bar: u64) -> bool {
        a < bar && b < bar && a + b == bar
    }

    /// Find the pickup, and report every measure that is not a full bar.
    fn pickup(&mut self, lengths: &[(u64, Option<u64>)]) -> Option<u64> {
        let mut pickup = None;
        let mut i = 0;
        while let Some(&(length, bar)) = lengths.get(i) {
            let next = lengths.get(i + 1).map(|(next, _)| *next);
            let Some(bar) = bar.filter(|bar| *bar != length) else {
                i += 1;
                continue;
            };
            if i == 0 && next.is_some() && 0 < length && length < bar {
                pickup = Some(length);
                if !self.measures[0].implicit {
                    self.note(Some(0), ImportIssue::PickupAssumed);
                }
            } else if next.is_some_and(|next| Self::add_up(length, next, bar)) {
                // One bar printed as two, over the end of a line of music.
                i += 1;
            } else if next.is_none() && pickup.is_some_and(|p| Self::add_up(length, p, bar)) {
                // The last measure gives back what the upbeat took.
            } else if let (Some(expected), Some(found)) =
                (Self::dur(bar, self.whole), Self::dur(length, self.whole))
            {
                self.note(Some(i), ImportIssue::MeasureLength { expected, found });
            }
            i += 1;
        }
        pickup
    }

    fn into_setting(mut self) -> Result<ImportedSetting, ImportError> {
        // Only staves that sing somewhere count.
        let staves: BTreeSet<StaffId> = self
            .measures
            .iter()
            .flat_map(|m| &m.staves)
            .filter(|(_, voices)| {
                voices
                    .iter()
                    .any(|(_, t)| t.entries.iter().any(|e| !e.heads.is_empty()))
            })
            .map(|(staff, _)| *staff)
            .collect();
        if staves.is_empty() {
            return Err(ImportError::new("the score has no notes", None));
        }
        let lengths = self.lengths();
        // Past this point every sum of durations fits a `Dur`.
        let total = lengths
            .iter()
            .fold(0_u64, |sum, (length, _)| sum.saturating_add(*length));
        if total > u64::from(u32::MAX) {
            return Err(Self::too_long());
        }
        let pickup = self.pickup(&lengths);
        let mut systems = Vec::new();
        for system in self.systems() {
            let measures: Option<_> = lengths[system.measures]
                .iter()
                .map(|(length, _)| Self::dur(*length, self.whole))
                .collect();
            systems.push(PrintedSystem {
                page: system.page,
                measures: measures.ok_or_else(Self::too_long)?,
            });
        }

        let mut lines: Vec<Line> = Vec::new();
        let mut lines_per_staff = Vec::new();
        for (staff_index, staff) in staves.iter().enumerate() {
            let mut bars: Vec<StaffBar> = self
                .measures
                .iter()
                .zip(&lengths)
                .map(|(measure, (length, _))| measure.staff_bar(*staff, *length))
                .collect();
            // With four staves or more, each voice has its own.
            let sides: &[Side] = if staves.len() < 4 && bars.iter().any(StaffBar::is_double) {
                &[Side::Upper, Side::Lower]
            } else {
                bars = bars.into_iter().map(StaffBar::into_single).collect();
                &[Side::Upper]
            };
            let top = lines.len();
            lines.extend(sides.iter().map(|_| Line::default()));
            lines_per_staff.push(sides.len());

            for (index, (bar, (length, _))) in bars.iter().zip(&lengths).enumerate() {
                let mut kept: HashSet<(u64, Pitch)> = HashSet::new();
                for (offset, side) in sides.iter().enumerate() {
                    let line_bar = bar.line(*side, *length);
                    if line_bar.gap {
                        let line = top + offset + 1;
                        self.note(Some(index), ImportIssue::GapFilled { line });
                    }
                    if line_bar.unison && sides.len() == 2 {
                        let staff = staff_index + 1;
                        self.note(Some(index), ImportIssue::UnisonAssumed { staff });
                    }
                    for item in line_bar.items {
                        kept.extend(item.head.map(|h| (item.start, h.pitch)));
                        lines[top + offset].items.push((index, item));
                    }
                }
                self.report_dropped(index, *staff, &kept);
            }
        }

        let mut melodies = Vec::with_capacity(lines.len());
        for (i, line) in lines.iter().enumerate() {
            melodies.push(line.melody(i + 1, self.whole, &mut self.notes)?);
        }
        let voices = Self::voice_names(&lines_per_staff);
        match (voices.len(), melodies.len()) {
            (0, 1) | (4, _) => {}
            (0, lines) => self.note(None, ImportIssue::VoicingUnclear { lines }),
            _ => self.note(None, ImportIssue::VoiceNamesGuessed),
        }
        let voicing = (!voices.is_empty()).then(|| {
            voices
                .iter()
                .zip(&melodies)
                .fold(Voicing::new(), |v, (voice, m)| v.with(*voice, m.clone()))
        });

        let mut seen = HashSet::new();
        self.notes.retain(|note| seen.insert(*note));
        self.notes.sort_by_key(|note| note.measure);
        Ok(ImportedSetting {
            melody: melodies.swap_remove(0),
            voicing,
            key: self.key,
            time: self.time,
            pickup: pickup.and_then(|p| Self::dur(p, self.whole)),
            systems,
            notes: self.notes,
        })
    }

    /// Report every head that was read but reached no line.
    fn report_dropped(&mut self, index: usize, staff: StaffId, kept: &HashSet<(u64, Pitch)>) {
        let voices = self.measures[index].staves.get(&staff);
        let dropped: Vec<Pitch> = voices
            .into_iter()
            .flatten()
            .flat_map(|(_, track)| &track.entries)
            .flat_map(|e| e.heads.iter().map(|h| (e.start, h.pitch)))
            .filter(|head| !kept.contains(head))
            .map(|(_, pitch)| pitch)
            .collect();
        for pitch in dropped {
            self.note(Some(index), ImportIssue::NoteDropped { pitch });
        }
    }

    /// The voices, top to bottom, from the number of lines on each staff. Empty
    /// for a lone melody and for more lines than there are voices.
    fn voice_names(lines_per_staff: &[usize]) -> &'static [Voice] {
        use Voice::{Alto, Bass, Soprano, Tenor};
        match (lines_per_staff.iter().sum::<usize>(), lines_per_staff) {
            (4, _) => &[Soprano, Alto, Tenor, Bass],
            (2, [2]) => &[Soprano, Alto],
            (2, _) => &[Soprano, Bass],
            (3, [1, 2]) => &[Soprano, Tenor, Bass],
            (3, _) => &[Soprano, Alto, Bass],
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::Voice;
    use crate::tune::melody::SlurFlag;

    /// Builds MusicXML the way Audiveris writes it: DOCTYPE line, two staves in
    /// one part, voices 1–2 above and 5–6 below, no `<mode>` in the key.
    struct Xml;

    impl Xml {
        const FOUR_FOUR: &str =
            "<key><fifths>-1</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time>";

        fn score(parts: &[&str]) -> String {
            let parts: String = parts
                .iter()
                .map(|p| format!("<part id=\"P\">{p}</part>"))
                .collect();
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
                 <!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0.3 Partwise//EN\" \
                 \"http://www.musicxml.org/dtds/partwise.dtd\">\n\
                 <score-partwise version=\"4.0.3\"><part-list/>{parts}</score-partwise>"
            )
        }

        /// A measure with `<divisions>2</divisions>` (an eighth is 1).
        fn first(attributes: &str, body: &str) -> String {
            format!(
                "<measure number=\"1\"><attributes><divisions>2</divisions>{attributes}\
                 </attributes>{body}</measure>"
            )
        }

        fn bar(body: &str) -> String {
            format!("<measure number=\"2\">{body}</measure>")
        }

        /// `at` is `"voice/staff"`; `extra` goes after the duration.
        fn note(pitch: &str, dur: u32, at: &str, extra: &str) -> String {
            let (voice, staff) = at.split_once('/').unwrap();
            format!(
                "<note>{}<duration>{dur}</duration><voice>{voice}</voice>{extra}\
                 <staff>{staff}</staff></note>",
                Xml::pitch(pitch)
            )
        }

        /// A further head on the stem of the note before.
        fn chord(pitch: &str, dur: u32, at: &str) -> String {
            Xml::note(pitch, dur, at, "").replacen("<note>", "<note><chord/>", 1)
        }

        /// `"Bb4"`, or `"r"` for a rest.
        fn pitch(s: &str) -> String {
            if s == "r" {
                return "<rest/>".into();
            }
            let (step, rest) = s.split_at(1);
            let octave = rest.trim_start_matches(['b', '#']);
            let alter = match &rest[..rest.len() - octave.len()] {
                "b" => "<alter>-1</alter>",
                "#" => "<alter>1</alter>",
                _ => "",
            };
            format!("<pitch><step>{step}</step>{alter}<octave>{octave}</octave></pitch>")
        }

        fn back(dur: u32) -> String {
            format!("<backup><duration>{dur}</duration></backup>")
        }

        fn forward(dur: u32) -> String {
            format!("<forward><duration>{dur}</duration></forward>")
        }
    }

    /// Short text forms of the results, so a failed test reads like music.
    struct Show;

    impl Show {
        /// `"F4:1/4 r:1/2"`; `~` tie, `(` slur start, `-` slur continue, `^` fermata.
        fn melody(m: &Melody) -> String {
            assert_eq!(m.phrases.len(), 1, "always one phrase");
            m.phrases[0]
                .events
                .iter()
                .map(|e| match e {
                    Event::Rest { dur } => format!("r:{}/{}", dur.num(), dur.den()),
                    Event::Note {
                        pitch,
                        dur,
                        tie,
                        slur,
                        fermata,
                    } => format!(
                        "{}{:?}{}{}:{}/{}{}{}",
                        match slur {
                            SlurFlag::None => "",
                            SlurFlag::Start => "(",
                            SlurFlag::Continue => "-",
                        },
                        pitch.step,
                        match pitch.alter {
                            -1 => "b",
                            1 => "#",
                            _ => "",
                        },
                        pitch.octave,
                        dur.num(),
                        dur.den(),
                        if *tie { "~" } else { "" },
                        if *fermata { "^" } else { "" },
                    ),
                })
                .collect::<Vec<_>>()
                .join(" ")
        }

        fn voice(s: &ImportedSetting, voice: Voice) -> String {
            Show::melody(s.voicing.as_ref().unwrap().get(voice).unwrap())
        }

        /// The issues, without the key's mode, which Audiveris never gives.
        fn issues(s: &ImportedSetting) -> Vec<(Option<usize>, ImportIssue)> {
            s.notes
                .iter()
                .filter(|n| n.issue != ImportIssue::ModeAssumed)
                .map(|n| (n.measure, n.issue))
                .collect()
        }

        fn read(parts: &[&str]) -> ImportedSetting {
            MusicXml::setting_from_str(&Xml::score(parts)).unwrap()
        }
    }

    #[test]
    fn lone_melody_with_key_and_time() {
        let body = [
            Xml::note("F4", 2, "1/1", ""),
            Xml::note("Bb4", 3, "1/1", ""),
            Xml::note("A4", 1, "1/1", ""),
            Xml::note("r", 2, "1/1", ""),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::melody(&s.melody), "F4:1/4 Bb4:3/8 A4:1/8 r:1/4");
        assert_eq!(s.voicing, None);
        assert_eq!(s.time, Some(TimeSig { beats: 4, unit: 4 }));
        assert_eq!(
            s.key,
            Some(Key {
                tonic: PitchClass {
                    step: Step::F,
                    alter: 0
                },
                mode: Mode::Major
            })
        );
        assert_eq!(s.pickup, None);
        assert_eq!(
            s.notes,
            [ImportNote {
                measure: Some(1),
                issue: ImportIssue::ModeAssumed
            }]
        );
    }

    #[test]
    fn missing_key_and_time_are_none_not_errors() {
        let s = Show::read(&[&Xml::first("", &Xml::note("C4", 2, "1/1", ""))]);
        assert_eq!((s.key, s.time, s.pickup), (None, None, None));
        assert_eq!(s.notes, []);
    }

    #[test]
    fn every_key_signature_maps_to_its_tonic() {
        let cases = [
            (-7, "major", Step::C, -1),
            (-1, "major", Step::F, 0),
            (0, "major", Step::C, 0),
            (3, "major", Step::A, 0),
            (7, "major", Step::C, 1),
            (-7, "minor", Step::A, -1),
            (0, "minor", Step::A, 0),
            (1, "minor", Step::E, 0),
            (3, "minor", Step::F, 1),
            (7, "minor", Step::A, 1),
        ];
        for (fifths, mode, step, alter) in cases {
            let key = format!("<key><fifths>{fifths}</fifths><mode>{mode}</mode></key>");
            let s = Show::read(&[&Xml::first(&key, &Xml::note("C4", 2, "1/1", ""))]);
            let got = s.key.unwrap();
            assert_eq!(got.tonic, PitchClass { step, alter }, "{fifths} {mode}");
            assert_eq!(got.mode == Mode::Minor, mode == "minor");
            assert_eq!(s.notes, []);
        }
    }

    #[test]
    fn unreadable_and_conflicting_signatures_are_notes() {
        let one = Xml::first(
            "<key><fifths>99</fifths></key><time><senza-misura/></time>",
            &Xml::note("C4", 8, "1/1", ""),
        );
        let two = "<measure><attributes><key><fifths>1</fifths><mode>major</mode></key>\
                   <time><beats>4</beats><beat-type>4</beat-type></time></attributes>"
            .to_string()
            + &Xml::note("C4", 8, "1/1", "")
            + "</measure>";
        let three = two
            .replace("<fifths>1<", "<fifths>2<")
            .replace("<beats>4<", "<beats>3<");
        let s = Show::read(&[&[one, two, three].concat()]);
        assert_eq!(s.key.unwrap().tonic.step, Step::G);
        assert_eq!(s.time, Some(TimeSig { beats: 4, unit: 4 }));
        let found = TimeSig { beats: 3, unit: 4 };
        assert_eq!(
            Show::issues(&s),
            [
                (Some(1), ImportIssue::KeyUnreadable),
                (Some(1), ImportIssue::TimeUnreadable),
                (Some(3), ImportIssue::KeyConflict),
                (Some(3), ImportIssue::TimeConflict { found }),
                (
                    Some(3),
                    ImportIssue::MeasureLength {
                        expected: Dur::new(3, 4).unwrap(),
                        found: Dur::whole()
                    }
                ),
            ]
        );
    }

    #[test]
    fn four_voices_on_two_staves_with_shared_stems() {
        // Beats 1–2: soprano and alto share a stem. Beats 3–4: they part, so
        // Audiveris opens voice 2 and jumps over the first half.
        let body = [
            Xml::note("A4", 4, "1/1", ""),
            Xml::chord("F4", 4, "1/1"),
            Xml::note("Bb4", 4, "1/1", ""),
            Xml::back(8),
            Xml::forward(4),
            Xml::note("G4", 2, "2/1", ""),
            Xml::note("E4", 2, "2/1", ""),
            Xml::back(8),
            Xml::note("C4", 8, "5/2", ""),
            Xml::back(8),
            Xml::note("F3", 4, "6/2", ""),
            Xml::note("C3", 4, "6/2", ""),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::voice(&s, Voice::Soprano), "A4:1/2 Bb4:1/2");
        assert_eq!(Show::voice(&s, Voice::Alto), "F4:1/2 G4:1/4 E4:1/4");
        assert_eq!(Show::voice(&s, Voice::Tenor), "C4:1/1");
        assert_eq!(Show::voice(&s, Voice::Bass), "F3:1/2 C3:1/2");
        assert_eq!(s.voicing.unwrap().get(Voice::Soprano), Some(&s.melody));
        assert_eq!(Show::issues(&ImportedSetting { voicing: None, ..s }), []);
    }

    #[test]
    fn stems_decide_which_voice_is_upper_even_when_voices_cross() {
        let body = [
            Xml::note("C4", 8, "1/1", "<stem>down</stem>"),
            Xml::back(8),
            Xml::note("A3", 8, "2/1", "<stem>up</stem>"),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::voice(&s, Voice::Soprano), "A3:1/1");
        assert_eq!(Show::voice(&s, Voice::Alto), "C4:1/1");
    }

    #[test]
    fn voice_numbers_do_not_decide_which_voice_is_upper() {
        let body = [
            Xml::note("C4", 8, "1/1", ""),
            Xml::back(8),
            Xml::note("A4", 8, "2/1", ""),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::melody(&s.melody), "A4:1/1");
    }

    #[test]
    fn four_single_staves_are_satb_in_score_order() {
        let parts = ["A4", "F4", "C4", "F3"]
            .map(|p| Xml::first(Xml::FOUR_FOUR, &Xml::note(p, 8, "1/1", "")));
        let s = Show::read(&[&parts[0], &parts[1], &parts[2], &parts[3]]);
        assert_eq!(Show::voice(&s, Voice::Soprano), "A4:1/1");
        assert_eq!(Show::voice(&s, Voice::Bass), "F3:1/1");
        assert_eq!(Show::issues(&s), []);
    }

    #[test]
    fn two_or_three_lines_get_guessed_names() {
        let upper = Xml::first(
            Xml::FOUR_FOUR,
            &(Xml::note("A4", 8, "1/1", "") + &Xml::chord("F4", 8, "1/1")),
        );
        let lower = Xml::first(Xml::FOUR_FOUR, &Xml::note("F3", 8, "1/1", ""));
        for (parts, voices) in [
            (vec![&*upper], vec![Voice::Soprano, Voice::Alto]),
            (vec![&*lower, &*lower], vec![Voice::Soprano, Voice::Bass]),
            (
                vec![&*upper, &*lower],
                vec![Voice::Soprano, Voice::Alto, Voice::Bass],
            ),
            (
                vec![&*lower, &*upper],
                vec![Voice::Soprano, Voice::Tenor, Voice::Bass],
            ),
        ] {
            let s = Show::read(&parts);
            let got: Vec<Voice> = s.voicing.as_ref().unwrap().iter().map(|(v, _)| v).collect();
            assert_eq!(got, voices);
            assert_eq!(Show::issues(&s), [(None, ImportIssue::VoiceNamesGuessed)]);
        }
    }

    #[test]
    fn more_than_four_lines_return_only_the_melody() {
        let song = Xml::first(Xml::FOUR_FOUR, &Xml::note("D5", 8, "1/1", ""));
        let two = Xml::first(
            Xml::FOUR_FOUR,
            &(Xml::note("A4", 8, "1/1", "") + &Xml::chord("F4", 8, "1/1")),
        );
        let s = Show::read(&[&song, &two, &two]);
        assert_eq!(Show::melody(&s.melody), "D5:1/1");
        assert_eq!(s.voicing, None);
        assert_eq!(
            Show::issues(&s),
            [(None, ImportIssue::VoicingUnclear { lines: 5 })]
        );
    }

    #[test]
    fn a_single_note_on_a_two_line_staff_is_a_unison() {
        let one = Xml::note("A4", 8, "1/1", "") + &Xml::chord("F4", 8, "1/1");
        let s = Show::read(&[&[
            Xml::first(Xml::FOUR_FOUR, &one),
            Xml::bar(&Xml::note("G4", 8, "1/1", "")),
        ]
        .concat()]);
        assert_eq!(Show::voice(&s, Voice::Soprano), "A4:1/1 G4:1/1");
        assert_eq!(Show::voice(&s, Voice::Alto), "F4:1/1 G4:1/1");
        assert!(Show::issues(&s).contains(&(Some(2), ImportIssue::UnisonAssumed { staff: 1 })));
    }

    #[test]
    fn a_hole_in_a_line_becomes_a_rest_and_a_note() {
        // The lower voice stops after beat 2 while the upper note goes on.
        let body = [
            Xml::note("A4", 8, "1/1", ""),
            Xml::back(8),
            Xml::note("F4", 4, "2/1", ""),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::voice(&s, Voice::Alto), "F4:1/2 r:1/2");
        assert!(Show::issues(&s).contains(&(Some(1), ImportIssue::GapFilled { line: 2 })));
    }

    #[test]
    fn a_part_that_ends_early_is_filled_with_rests() {
        let bar = Xml::first(Xml::FOUR_FOUR, &Xml::note("A4", 8, "1/1", ""));
        let long = bar.clone() + &Xml::bar(&Xml::note("F4", 8, "1/1", ""));
        let s = Show::read(&[&long, &bar]);
        assert_eq!(Show::voice(&s, Voice::Bass), "A4:1/1 r:1/1");
        assert!(Show::issues(&s).contains(&(Some(2), ImportIssue::GapFilled { line: 2 })));
    }

    #[test]
    fn a_middle_note_of_a_chord_is_reported() {
        let body = [
            Xml::note("C5", 8, "1/1", ""),
            Xml::chord("A4", 8, "1/1"),
            Xml::chord("F4", 8, "1/1"),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::voice(&s, Voice::Soprano), "C5:1/1");
        assert_eq!(Show::voice(&s, Voice::Alto), "F4:1/1");
        let pitch = Pitch {
            step: Step::A,
            alter: 0,
            octave: 4,
        };
        assert!(Show::issues(&s).contains(&(Some(1), ImportIssue::NoteDropped { pitch })));
    }

    #[test]
    fn a_third_voice_joins_the_line_with_room_for_it() {
        // Audiveris often opens a new voice in the middle of a bar.
        let body = [
            Xml::note("C5", 8, "1/1", ""),
            Xml::back(8),
            Xml::note("A4", 4, "2/1", ""),
            Xml::back(4),
            Xml::forward(4),
            Xml::note("F4", 4, "3/1", ""),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::voice(&s, Voice::Alto), "A4:1/2 F4:1/2");
        assert_eq!(Show::issues(&s), [(None, ImportIssue::VoiceNamesGuessed)]);
    }

    #[test]
    fn a_whole_measure_rest_lasts_as_long_as_the_measure() {
        // Audiveris can give such a rest a whole note's length in any meter.
        let time = "<time><beats>3</beats><beat-type>4</beat-type></time>";
        let sung = Xml::first(time, &Xml::note("A4", 6, "1/1", ""))
            + &Xml::bar(&Xml::note("A4", 6, "1/1", ""));
        let rest = "<note><rest measure=\"yes\"/><duration>8</duration><voice>1</voice></note>";
        let other = Xml::first(time, rest) + &Xml::bar(&Xml::note("F3", 6, "1/1", ""));
        let s = Show::read(&[&sung, &other]);
        assert_eq!(Show::voice(&s, Voice::Bass), "r:3/4 F3:3/4");
        assert_eq!(Show::issues(&s), [(None, ImportIssue::VoiceNamesGuessed)]);
    }

    #[test]
    fn ties_slurs_and_fermatas_come_through() {
        let slur = |t: &str| format!("<notations><slur number=\"1\" type=\"{t}\"/></notations>");
        let body = [
            Xml::note("A4", 1, "1/1", &slur("start")),
            Xml::note("G4", 1, "1/1", ""),
            Xml::note("F4", 2, "1/1", &slur("stop")),
            Xml::note("C5", 2, "1/1", "<tie type=\"start\"/>"),
            Xml::note(
                "C5",
                2,
                "1/1",
                "<tie type=\"stop\"/><notations><fermata/></notations>",
            ),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(
            Show::melody(&s.melody),
            "(A4:1/8 -G4:1/8 -F4:1/4 C5:1/4~ C5:1/4^"
        );
        assert_eq!(s.melody.lyric_capacity(), [2]);
        assert_eq!(Show::issues(&s), []);
    }

    #[test]
    fn heads_on_one_stem_keep_their_own_slurs_or_share_the_only_one() {
        let slur = |t: &str| format!("<notations><slur type=\"{t}\"/></notations>");
        let chord = |p: &str, extra: &str| {
            Xml::note(p, 4, "1/1", extra).replacen("<note>", "<note><chord/>", 1)
        };
        // Two slurs start on one stem and end on two.
        let own = [
            Xml::note("A4", 4, "1/1", &slur("start")),
            chord("F4", &slur("start")),
            Xml::note("G4", 4, "1/1", &slur("stop")),
            Xml::back(4),
            Xml::note("E4", 4, "2/1", &slur("stop")),
        ]
        .concat();
        // One slur is drawn for both voices.
        let shared = [
            Xml::note("A4", 4, "1/1", &slur("start")),
            chord("F4", ""),
            Xml::note("G4", 4, "1/1", ""),
            chord("E4", &slur("stop")),
        ]
        .concat();
        for body in [own, shared] {
            let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
            assert_eq!(Show::voice(&s, Voice::Soprano), "(A4:1/2 -G4:1/2");
            assert_eq!(Show::voice(&s, Voice::Alto), "(F4:1/2 -E4:1/2");
            assert_eq!(Show::issues(&s), [(None, ImportIssue::VoiceNamesGuessed)]);
        }
    }

    #[test]
    fn a_slur_over_a_line_break_is_one_slur() {
        // Audiveris writes start+continue at the break, then continue+stop.
        let ends = |a: &str, b: &str| {
            format!("<notations><slur type=\"{a}\"/><slur type=\"{b}\"/></notations>")
        };
        let one = Xml::note("A4", 8, "1/1", &ends("start", "continue"));
        let two = Xml::note("G4", 8, "1/1", &ends("continue", "stop"));
        let s = Show::read(&[&(Xml::first(Xml::FOUR_FOUR, &one) + &Xml::bar(&two))]);
        assert_eq!(Show::melody(&s.melody), "(A4:1/1 -G4:1/1");
        assert_eq!(Show::issues(&s), []);
    }

    #[test]
    fn broken_ties_and_slurs_are_removed_and_reported() {
        let start = "<notations><slur type=\"start\"/></notations>";
        let body = [
            Xml::note("A4", 2, "1/1", "<tie type=\"start\"/>"),
            Xml::note("G4", 2, "1/1", start),
            Xml::note("F4", 2, "1/1", ""),
            Xml::note("F4", 2, "1/1", ""),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::melody(&s.melody), "A4:1/4 G4:1/4 F4:1/4 F4:1/4");
        assert_eq!(
            Show::issues(&s),
            [
                (Some(1), ImportIssue::TieDropped { line: 1 }),
                (Some(1), ImportIssue::SlurDropped { line: 1 }),
            ]
        );
    }

    #[test]
    fn a_beam_holds_one_syllable() {
        let beam = |t: &str| format!("<beam number=\"1\">{t}</beam>");
        let cases = [
            // Two beams, and two notes with a flag each.
            (
                vec!["begin", "end", "begin", "continue", "end", "", ""],
                "(A4:1/8 -A4:1/8 (A4:1/8 -A4:1/8 -A4:1/8 A4:1/8 A4:1/8",
            ),
            // The start of one beam and the end of another were not read.
            (
                vec!["end", "", "begin", "", "end", "begin", "begin"],
                "A4:1/8 A4:1/8 A4:1/8 A4:1/8 A4:1/8 A4:1/8 A4:1/8",
            ),
        ];
        for (beams, expected) in cases {
            let body: String = beams
                .iter()
                .map(|t| {
                    let extra = if t.is_empty() { String::new() } else { beam(t) };
                    Xml::note("A4", 1, "1/1", &extra)
                })
                .collect();
            let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
            assert_eq!(Show::melody(&s.melody), expected);
        }
    }

    #[test]
    fn a_beam_and_a_slur_that_meet_are_one_syllable() {
        let slur = |t: &str| format!("<notations><slur type=\"{t}\"/></notations>");
        let beam = |t: &str| format!("<beam number=\"1\">{t}</beam>");
        let body = [
            Xml::note("A4", 2, "1/1", &slur("start")),
            Xml::note("G4", 1, "1/1", &(beam("begin") + &slur("stop"))),
            Xml::note("F4", 1, "1/1", &beam("end")),
            // The other way round.
            Xml::note("G4", 1, "1/1", &beam("begin")),
            Xml::note("A4", 1, "1/1", &(beam("end") + &slur("start"))),
            Xml::note("F4", 2, "1/1", &slur("stop")),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(
            Show::melody(&s.melody),
            "(A4:1/4 -G4:1/8 -F4:1/8 (G4:1/8 -A4:1/8 -F4:1/4"
        );
        assert_eq!(Show::issues(&s), []);
    }

    #[test]
    fn a_beam_counts_for_every_head_on_its_stems() {
        let beam = |t: &str| format!("<beam number=\"1\">{t}</beam>");
        let body = [
            Xml::note("A4", 1, "1/1", &beam("begin")),
            Xml::chord("F4", 1, "1/1"),
            Xml::note("G4", 1, "1/1", &beam("end")),
            Xml::chord("E4", 1, "1/1"),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::voice(&s, Voice::Soprano), "(A4:1/8 -G4:1/8");
        assert_eq!(Show::voice(&s, Voice::Alto), "(F4:1/8 -E4:1/8");
    }

    #[test]
    fn a_short_first_measure_is_the_pickup() {
        let up = Xml::note("F4", 2, "1/1", "");
        let marked = Xml::first(Xml::FOUR_FOUR, &up).replace("number=\"1\"", "implicit=\"yes\"");
        let rest =
            Xml::bar(&Xml::note("A4", 8, "1/1", "")) + &Xml::bar(&Xml::note("G4", 6, "1/1", ""));
        let s = Show::read(&[&(marked + &rest)]);
        assert_eq!(s.pickup, Some(Dur::quarter()));
        assert_eq!(Show::issues(&s), []);

        let s = Show::read(&[&(Xml::first(Xml::FOUR_FOUR, &up) + &rest)]);
        assert_eq!(s.pickup, Some(Dur::quarter()));
        assert_eq!(Show::issues(&s), [(Some(1), ImportIssue::PickupAssumed)]);
    }

    #[test]
    fn a_bar_split_over_two_lines_of_music_is_fine_but_a_short_bar_is_not() {
        let bar = |d| Xml::bar(&Xml::note("A4", d, "1/1", ""));
        let full = Xml::first(Xml::FOUR_FOUR, &Xml::note("F4", 8, "1/1", ""));
        let s = Show::read(&[&[full.clone(), bar(6), bar(2), bar(8)].concat()]);
        assert_eq!(Show::issues(&s), []);

        let s = Show::read(&[&[full, bar(6), bar(8), bar(9)].concat()]);
        let expected = Dur::whole();
        let long = |num, den| ImportIssue::MeasureLength {
            expected,
            found: Dur::new(num, den).unwrap(),
        };
        assert_eq!(
            Show::issues(&s),
            [(Some(2), long(3, 4)), (Some(4), long(9, 8))]
        );
    }

    #[test]
    fn what_the_kernel_cannot_hold_is_reported_not_guessed() {
        let body = [
            "<note><grace/><pitch><step>B</step><octave>4</octave></pitch></note>".to_string(),
            Xml::note("A4", 4, "1/1", "<lyric><text>O</text></lyric>"),
            Xml::note("G4", 2, "1/1", "").replace("<step>G</step>", "<step>H</step>"),
            Xml::note("F4", 2, "1/1", ""),
            "<barline><repeat direction=\"backward\"/></barline>".to_string(),
        ]
        .concat();
        let transposing = "<transpose><chromatic>-2</chromatic></transpose>";
        let s = Show::read(&[&Xml::first(
            &(Xml::FOUR_FOUR.to_string() + transposing),
            &body,
        )]);
        assert_eq!(Show::melody(&s.melody), "A4:1/2 r:1/4 F4:1/4");
        assert_eq!(
            Show::issues(&s),
            [
                (None, ImportIssue::LyricsIgnored),
                (Some(1), ImportIssue::TransposingPart),
                (Some(1), ImportIssue::SmallNoteDropped),
                (Some(1), ImportIssue::NoteUnreadable),
                (Some(1), ImportIssue::RepeatIgnored),
                (Some(1), ImportIssue::GapFilled { line: 1 }),
            ]
        );
    }

    #[test]
    fn divisions_may_change_between_pages() {
        let page_two = "<measure><attributes><divisions>3</divisions></attributes>".to_string()
            + &Xml::note("G4", 1, "1/1", "").repeat(12)
            + "</measure>";
        let s =
            Show::read(
                &[&(Xml::first(Xml::FOUR_FOUR, &Xml::note("A4", 8, "1/1", "")) + &page_two)],
            );
        let shown = Show::melody(&s.melody);
        assert!(shown.starts_with("A4:1/1 G4:1/12 G4:1/12"), "{shown}");
        assert_eq!(Show::issues(&s), []);
    }

    #[test]
    fn errors_only_when_there_is_no_music_to_return() {
        let note = |d: &str| {
            Xml::first("", &Xml::note("C4", 2, "1/1", ""))
                .replace("<divisions>2<", &format!("<divisions>{d}<"))
        };
        let cases = [
            ("".to_string(), "XML"),
            ("<score-partwise><part></score-partwise>".into(), "XML"),
            ("<score-timewise/>".into(), "score-partwise"),
            ("<html/>".into(), "score-partwise"),
            (Xml::score(&[]), "no notes"),
            (
                Xml::score(&[&Xml::first("", &Xml::note("r", 2, "1/1", ""))]),
                "no notes",
            ),
            (Xml::score(&[&note("0")]), "divisions"),
            (Xml::score(&[&note("4000000000")]), "divisions"),
        ];
        for (xml, word) in cases {
            let err = MusicXml::setting_from_str(&xml).expect_err(word);
            assert!(err.to_string().contains(word), "{err} should say {word}");
        }
    }

    #[test]
    fn a_voice_of_rests_does_not_hide_or_split_a_lone_melody() {
        let body = [
            Xml::note("r", 8, "1/1", ""),
            Xml::back(8),
            Xml::note("C5", 8, "2/1", "<stem>down</stem>"),
        ]
        .concat();
        let s = Show::read(&[&Xml::first(Xml::FOUR_FOUR, &body)]);
        assert_eq!(Show::melody(&s.melody), "C5:1/1");
        assert_eq!(s.voicing, None);
        assert_eq!(Show::issues(&s), []);
    }

    #[test]
    fn a_resting_voice_stays_a_rest_beside_the_singing_one() {
        // Bar 1 shows two lines. In bar 2 the stem says who sings.
        let both = Xml::note("A4", 8, "1/1", "") + &Xml::chord("F4", 8, "1/1");
        for (stem, soprano, alto) in [("up", "G4:1/1", "r:1/1"), ("down", "r:1/1", "G4:1/1")] {
            let two = [
                Xml::note("r", 8, "1/1", ""),
                Xml::back(8),
                Xml::note("G4", 8, "2/1", &format!("<stem>{stem}</stem>")),
            ]
            .concat();
            let s = Show::read(&[&(Xml::first(Xml::FOUR_FOUR, &both) + &Xml::bar(&two))]);
            assert_eq!(Show::voice(&s, Voice::Soprano), format!("A4:1/1 {soprano}"));
            assert_eq!(Show::voice(&s, Voice::Alto), format!("F4:1/1 {alto}"));
        }
    }

    #[test]
    fn huge_numbers_are_an_error_or_a_note_never_a_panic() {
        // The finest grid that is allowed, then a coarse one: every note counts
        // 2^61 ticks, so nine of them pass the end of a u64.
        let grid = "<measure><attributes><divisions>536870912</divisions></attributes></measure>";
        let short = Xml::note("C4", 1, "1/1", "");
        let long = Xml::note("C4", u32::MAX, "1/1", "").repeat(9);
        let far = Xml::forward(u32::MAX).repeat(9);
        for body in [long.clone(), far.clone() + &short, far + &long] {
            let bars = [&short, &body, &short, &body].map(|b| Xml::first(Xml::FOUR_FOUR, b));
            let xml = Xml::score(&[&(grid.to_string() + &bars.concat())])
                .replace("<divisions>2<", "<divisions>1<");
            let err = MusicXml::setting_from_str(&xml).expect_err("does not fit");
            assert!(err.to_string().contains("too long"), "{err}");
        }
    }

    /// Two parts of one staff each, as Audiveris writes a hymn: `lines` printed
    /// lines of one 4/4 bar, the same four quarters in each. `low` is the lower
    /// staff's bar.
    struct Lines;

    impl Lines {
        const PAGE: &str = "<print new-page=\"yes\"/>";
        const LINE: &str = "<print new-system=\"yes\"/>";
        const BASS: &str = "<attributes><clef><sign>F</sign><line>4</line></clef></attributes>";

        fn key(fifths: i8) -> String {
            format!(
                "<key><fifths>{fifths}</fifths></key>\
                 <time><beats>4</beats><beat-type>4</beat-type></time>"
            )
        }

        fn quarters(pitches: &str) -> String {
            pitches
                .split(' ')
                .map(|p| Xml::note(p, 2, "1/1", ""))
                .collect()
        }

        /// The low staff's line, read back with the given clefs missing.
        fn low(key: i8, low: &[&str], missing: &[(u32, usize)]) -> (String, ImportedSetting) {
            let mut upper = Xml::first(&Lines::key(key), &Lines::quarters("C5 C5 C5 C5"));
            let mut lower = Xml::first(&Lines::key(key), low[0]);
            for bar in &low[1..] {
                let print = if bar.starts_with(Lines::PAGE) {
                    Lines::PAGE
                } else {
                    Lines::LINE
                };
                upper += &Xml::bar(&format!("{print}{}", Lines::quarters("C5 C5 C5 C5")));
                lower += &Xml::bar(bar);
            }
            let missing: Vec<MissingClef> = missing
                .iter()
                .map(|&(page, staff)| MissingClef { page, staff })
                .collect();
            let s = MusicXml::setting_with_missing_clefs(&Xml::score(&[&upper, &lower]), &missing)
                .unwrap();
            (Show::voice(&s, Voice::Bass), s)
        }
    }

    #[test]
    fn a_missing_clef_on_the_low_staff_means_bass_clef() {
        // Read as treble, the four notes sit twelve steps too high. In F major
        // the third one is B flat, and the last has its own sharp.
        let sharp = "<accidental>sharp</accidental>";
        let line = Lines::quarters("A4 F4 G5") + &Xml::note("D5", 2, "1/1", sharp);
        let line2 = format!("{}{line}", Lines::LINE);
        let (bass, s) = Lines::low(-1, &[&line, &line2], &[(1, 4)]);
        assert_eq!(
            bass,
            "A4:1/4 F4:1/4 G5:1/4 D5:1/4 C3:1/4 A2:1/4 Bb3:1/4 F#3:1/4"
        );
        assert_eq!(
            Show::issues(&s),
            [
                (
                    Some(2),
                    ImportIssue::ClefAssumed {
                        staff: 2,
                        bass: true
                    }
                ),
                (None, ImportIssue::VoiceNamesGuessed),
            ]
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_clef_found_later_in_the_line_ends_the_correction() {
        let line = Lines::quarters("A4 F4") + Lines::BASS + &Lines::quarters("C3 A2");
        let next = format!("{}{}", Lines::LINE, Lines::quarters("C3 C3 C3 C3"));
        let (bass, _) = Lines::low(0, &[&line, &next], &[(1, 2)]);
        assert_eq!(
            bass,
            "C3:1/4 A2:1/4 C3:1/4 A2:1/4 C3:1/4 C3:1/4 C3:1/4 C3:1/4"
        );
    }

    #[test]
    fn an_odd_clef_on_the_low_staff_is_a_misread_bass_clef() {
        // The old bass clef taken for a tenor clef: four letters too high.
        let tenor = Lines::BASS.replace('F', "C");
        let line = tenor + &Lines::quarters("G3 E3 G3 E3");
        let next = format!("{}{}", Lines::LINE, Lines::quarters("G3 G3 G3 G3"));
        let last = format!(
            "{}{}{}",
            Lines::LINE,
            Lines::BASS,
            Lines::quarters("C3 C3 C3 C3")
        );
        let (bass, s) = Lines::low(0, &[&line, &next, &last], &[]);
        assert_eq!(
            bass,
            "C3:1/4 A2:1/4 C3:1/4 A2:1/4 C3:1/4 C3:1/4 C3:1/4 C3:1/4 \
             C3:1/4 C3:1/4 C3:1/4 C3:1/4"
        );
        let issue = ImportIssue::ClefAssumed {
            staff: 2,
            bass: true,
        };
        assert!(Show::issues(&s).contains(&(Some(1), issue)));
        // The same clef does not make the next line's missing one a tenor clef.
        let missing = format!("{}{}", Lines::LINE, Lines::quarters("A4 A4 A4 A4"));
        let (bass, _) = Lines::low(0, &[&line, &missing], &[(1, 4)]);
        assert!(bass.ends_with("C3:1/4 C3:1/4 C3:1/4 C3:1/4"), "{bass}");
    }

    #[test]
    fn a_treble_clef_on_the_low_staff_is_believed() {
        let treble = Lines::BASS.replace('F', "G").replace('4', "2");
        let line = treble + &Lines::quarters("E4 E4 E4 E4");
        let (bass, s) = Lines::low(0, &[&line], &[]);
        assert_eq!(bass, "E4:1/4 E4:1/4 E4:1/4 E4:1/4");
        assert_eq!(Show::issues(&s), [(None, ImportIssue::VoiceNamesGuessed)]);
    }

    #[test]
    fn an_accidental_lasts_for_its_measure_under_the_assumed_clef() {
        let natural = "<accidental>natural</accidental>";
        let line = Xml::note("G5", 2, "1/1", natural) + &Lines::quarters("G5 G4 G5");
        let next = format!("{}{}", Lines::LINE, Lines::quarters("G5 G5 G5 G5"));
        let (bass, _) = Lines::low(-1, &[&line, &next], &[(1, 2), (1, 4)]);
        assert_eq!(
            bass,
            "B3:1/4 B3:1/4 Bb2:1/4 B3:1/4 Bb3:1/4 Bb3:1/4 Bb3:1/4 Bb3:1/4"
        );
    }

    #[test]
    fn staves_that_disagree_have_the_key_with_the_most_signs() {
        // The top staff loses a flat in its second line. The low staff has no key
        // at all, then one flat too few. The key is E flat major.
        let key =
            |fifths: i8| format!("<attributes><key><fifths>{fifths}</fifths></key></attributes>");
        let natural = "<accidental>natural</accidental>";
        let line = Lines::LINE;
        let upper = Xml::first(&Lines::key(-3), &Lines::quarters("Eb5 Ab4 Bb4 C5"))
            + &Xml::bar(&format!(
                "{line}{}{}",
                key(-2),
                Lines::quarters("Eb5 A4 Bb4 C5")
            ));
        let lower = Xml::first("", &Lines::quarters("E3 A3 B3 F#3"))
            + &Xml::bar(&format!(
                "{line}{}{}{}{}",
                key(-2),
                Xml::note("A3", 2, "1/1", natural),
                Lines::quarters("A3 A2"),
                Lines::quarters("Bb2")
            ));
        let s = MusicXml::setting_from_str(&Xml::score(&[&upper, &lower])).unwrap();
        assert_eq!(
            Show::melody(&s.melody),
            "Eb5:1/4 Ab4:1/4 Bb4:1/4 C5:1/4 Eb5:1/4 Ab4:1/4 Bb4:1/4 C5:1/4"
        );
        assert_eq!(
            Show::voice(&s, Voice::Bass),
            "Eb3:1/4 Ab3:1/4 Bb3:1/4 F3:1/4 A3:1/4 A3:1/4 Ab2:1/4 Bb2:1/4"
        );
        assert_eq!(
            s.key.unwrap().tonic,
            PitchClass {
                step: Step::E,
                alter: -1
            }
        );
        let issues = Show::issues(&s);
        for (measure, staff) in [(2, 1), (1, 2), (2, 2)] {
            let wanted = (Some(measure), ImportIssue::KeyAssumed { staff });
            assert!(issues.contains(&wanted), "{issues:?}");
        }
        assert!(!issues.contains(&(Some(2), ImportIssue::KeyConflict)));
    }

    #[test]
    fn a_better_key_in_a_later_line_is_the_hymns_key() {
        let key = "<attributes><key><fifths>3</fifths></key></attributes>";
        let upper = Xml::first(&Lines::key(1), &Lines::quarters("C5 F#5 G5 A4"))
            + &Xml::bar(&format!(
                "{}{key}{}",
                Lines::LINE,
                Lines::quarters("C#5 F#5 G#5 A4")
            ));
        let lower = Xml::first("", &Lines::quarters("A3 A3 A3 A3"))
            + &Xml::bar(&format!(
                "{}{}",
                Lines::LINE,
                Lines::quarters("A3 A3 A3 A3")
            ));
        let s = MusicXml::setting_from_str(&Xml::score(&[&upper, &lower])).unwrap();
        assert_eq!(
            s.key.unwrap().tonic,
            PitchClass {
                step: Step::A,
                alter: 0
            }
        );
        assert_eq!(
            Show::melody(&s.melody),
            "C#5:1/4 F#5:1/4 G#5:1/4 A4:1/4 C#5:1/4 F#5:1/4 G#5:1/4 A4:1/4"
        );
    }

    #[test]
    fn a_key_change_on_every_staff_is_real() {
        let change = "<attributes><key><fifths>1</fifths></key></attributes>";
        let part = Xml::first(&Lines::key(-1), &Lines::quarters("Bb4 Bb4 Bb4 Bb4"))
            + &Xml::bar(&format!("{change}{}", Lines::quarters("B4 B4 B4 F#4")));
        let s = MusicXml::setting_from_str(&Xml::score(&[&part, &part])).unwrap();
        assert_eq!(s.key.unwrap().tonic.step, Step::F);
        assert_eq!(
            Show::melody(&s.melody),
            "Bb4:1/4 Bb4:1/4 Bb4:1/4 Bb4:1/4 B4:1/4 B4:1/4 B4:1/4 F#4:1/4"
        );
        assert!(Show::issues(&s).contains(&(Some(2), ImportIssue::KeyConflict)));
    }

    /// Pages as homr writes them: one part for each staff, and after each note a
    /// comment that says where on the page it stands.
    struct Homr;

    impl Homr {
        /// A part from its lines: `(height on the page, bars of quarters)`.
        fn part(clef: &str, divisions: u32, lines: &[(u32, &[&str])]) -> String {
            let mut part = String::new();
            for (l, (y, bars)) in lines.iter().enumerate() {
                for (b, bar) in bars.iter().enumerate() {
                    let start = match (l, b) {
                        (0, 0) => format!(
                            "<attributes><divisions>{divisions}</divisions>{}\
                             <clef><sign>{clef}</sign></clef></attributes>",
                            Lines::key(0)
                        ),
                        (_, 0) => Lines::LINE.to_string(),
                        _ => String::new(),
                    };
                    let at = format!("<!-- imgpos: 99, {y} --></note>");
                    let notes: String = bar
                        .split(' ')
                        .map(|p| Xml::note(p, divisions, "1/1", "").replace("</note>", &at))
                        .collect();
                    part += &Xml::bar(&(start + &notes));
                }
            }
            part
        }

        fn page(parts: &[String]) -> String {
            Xml::score(&parts.iter().map(String::as_str).collect::<Vec<_>>())
        }

        fn letters(m: &Melody) -> String {
            Show::melody(m).replace(":1/4", "")
        }
    }

    #[test]
    fn pages_follow_each_other() {
        // The two files count time in different steps.
        let one = Homr::page(&[
            Homr::part("G", 2, &[(100, &["C5 C5 C5 C5"]), (300, &["D5 D5 D5 D5"])]),
            Homr::part("F", 2, &[(200, &["C3 C3 C3 C3"]), (400, &["D3 D3 D3 D3"])]),
        ]);
        let two = Homr::page(&[
            Homr::part("G", 6, &[(100, &["E5 E5 E5 E5", "F5 F5 F5 F5"])]),
            Homr::part("F", 6, &[(200, &["E3 E3 E3 E3", "F3 F3 F3 F3"])]),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &one), (3, &two)]).unwrap();
        assert_eq!(
            Homr::letters(&s.melody),
            "C5 C5 C5 C5 D5 D5 D5 D5 E5 E5 E5 E5 F5 F5 F5 F5"
        );
        let bass = s.voicing.as_ref().unwrap().get(Voice::Bass).unwrap();
        assert_eq!(
            Homr::letters(bass),
            "C3 C3 C3 C3 D3 D3 D3 D3 E3 E3 E3 E3 F3 F3 F3 F3"
        );
        let systems: Vec<_> = s
            .systems
            .iter()
            .map(|s| (s.page, s.measures.len()))
            .collect();
        assert_eq!(systems, [(1, 1), (1, 1), (3, 2)]);
    }

    #[test]
    fn lines_taken_for_other_instruments_go_back_in_page_order() {
        let quarters = |p: &str| [p; 4].join(" ");
        let [c5, d5, e5] = ["C5", "D5", "E5"].map(quarters);
        let [c3, d3, e3] = ["C3", "D3", "E3"].map(quarters);
        // The second line stands between the two of the first pair.
        let pairs = [
            Homr::part("G", 2, &[(100, &[&c5]), (500, &[&e5])]),
            Homr::part("F", 2, &[(200, &[&c3]), (600, &[&e3])]),
            Homr::part("G", 4, &[(300, &[&d5])]),
            Homr::part("F", 4, &[(400, &[&d3])]),
        ];
        let s = MusicXml::setting_from_pages(&[(1, &Homr::page(&pairs))]).unwrap();
        assert_eq!(Homr::letters(&s.melody), [&*c5, &d5, &e5].join(" "));
        let bass = s.voicing.as_ref().unwrap().get(Voice::Bass).unwrap();
        assert_eq!(Homr::letters(bass), [&*c3, &d3, &e3].join(" "));
        assert_eq!(s.systems.len(), 3);
        assert!(
            !Show::issues(&s)
                .iter()
                .any(|(_, i)| *i == ImportIssue::KeyConflict)
        );
    }

    #[test]
    fn four_voices_on_four_staves_stay_four() {
        let part = |clef, note: &str| Homr::part(clef, 2, &[(100, &[&[note; 4].join(" ")])]);
        let score = Homr::page(&[
            part("G", "C5"),
            part("G", "G4"),
            part("G", "E4"),
            part("F", "C3"),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &score)]).unwrap();
        assert_eq!(Show::voice(&s, Voice::Tenor), "E4:1/4 E4:1/4 E4:1/4 E4:1/4");
        assert_eq!(s.systems.len(), 1);
    }

    #[test]
    fn a_staff_with_too_few_bars_does_not_move_the_next_line() {
        let page = Homr::page(&[
            Homr::part(
                "G",
                2,
                &[
                    (100, &["C5 C5 C5 C5", "D5 D5 D5 D5"]),
                    (300, &["E5 E5 E5 E5"]),
                ],
            ),
            Homr::part("F", 2, &[(200, &["C3 C3 C3 C3"]), (400, &["E3 E3 E3 E3"])]),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &page)]).unwrap();
        assert_eq!(
            Show::voice(&s, Voice::Bass),
            "C3:1/4 C3:1/4 C3:1/4 C3:1/4 r:1/1 E3:1/4 E3:1/4 E3:1/4 E3:1/4"
        );
    }

    impl Homr {
        /// The two staves of a piano, as one part with a chord in each bar.
        fn piano(divisions: u32, lines: &[(u32, usize)]) -> String {
            let mut part = String::new();
            for (l, &(y, bars)) in lines.iter().enumerate() {
                for b in 0..bars {
                    let start = match (l, b) {
                        (0, 0) => format!(
                            "<attributes><divisions>{divisions}</divisions>{}\
                             <clef number=\"1\"><sign>G</sign></clef>\
                             <clef number=\"2\"><sign>F</sign></clef></attributes>",
                            Lines::key(0)
                        ),
                        (_, 0) => Lines::LINE.to_string(),
                        _ => String::new(),
                    };
                    let whole = divisions * 4;
                    let notes = [
                        Xml::note("G4", whole, "1/1", ""),
                        Xml::chord("B4", whole, "1/1"),
                        Xml::back(whole),
                        Xml::note("G2", whole, "2/2", ""),
                    ];
                    let at = format!("<!-- imgpos: 99, {y} --></note>");
                    let notes = notes.concat().replace("</note>", &at);
                    part += &Xml::bar(&(start + &notes));
                }
            }
            part
        }

        /// The voices, a line each, without the lengths of quarters.
        fn voices(s: &ImportedSetting) -> Vec<String> {
            let voices = s.voicing.as_ref().unwrap();
            [Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass]
                .iter()
                .filter_map(|v| voices.get(*v).map(Homr::letters))
                .collect()
        }
    }

    #[test]
    fn a_time_signature_on_one_staff_is_reported_once() {
        // Made up by homr in the middle of the low staff.
        let three =
            "<attributes><time><beats>3</beats><beat-type>4</beat-type></time></attributes>";
        let lines: &[(u32, &[&str])] = &[
            (100, &["C5 C5 C5 C5"]),
            (300, &["C5 C5 C5"]),
            (500, &["C5 C5 C5"]),
        ];
        let low =
            Homr::part("F", 2, lines).replacen(Lines::LINE, &format!("{}{three}", Lines::LINE), 1);
        let page = Homr::page(&[Homr::part("G", 2, lines), low]);
        let s = MusicXml::setting_from_pages(&[(1, &page)]).unwrap();
        let found = TimeSig { beats: 3, unit: 4 };
        let issue = ImportIssue::TimeConflict { found };
        let mut issues = Show::issues(&s);
        issues.retain(|(_, i)| *i == issue);
        assert_eq!(issues, [(Some(2), issue)]);
    }

    #[test]
    fn misread_lengths_are_repaired_page_by_page() {
        // The soprano's second note is read as a half note in bar 1. Bar 2 of
        // the bass is right, and starts on time again.
        let long = |part: String| {
            part.replacen(
                "<octave>5</octave></pitch><duration>2",
                "<octave>5</octave></pitch><duration>4",
                1,
            )
        };
        let page = Homr::page(&[
            long(Homr::part(
                "G",
                2,
                &[(100, &["C5 D5 E5 F5", "G5 G5 G5 G5"])],
            )),
            Homr::part("F", 2, &[(200, &["C3 D3 E3 F3", "G3 G3 G3 G3"])]),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &page)]).unwrap();
        assert_eq!(Homr::letters(&s.melody), "C5 D5 E5 F5 G5 G5 G5 G5");
        let mut issues = Show::issues(&s);
        issues.retain(|(measure, _)| measure.is_some());
        assert_eq!(issues, [(Some(1), ImportIssue::LengthsAssumed)]);
        // Another program's file stays as it is.
        let s = MusicXml::setting_from_str(&page).unwrap();
        assert!(Homr::letters(&s.melody).starts_with("C5:1/2 D5"));
    }

    #[test]
    fn a_solo_with_piano_gives_only_the_solo() {
        // First the piano plays alone: homr then makes up a staff of rests.
        let page = Homr::page(&[
            Homr::part("G", 2, &[(0, &["r r r r"]), (300, &["C5 D5 E5 F5"])]).replacen(
                "<!-- imgpos: 99, 0 -->",
                "",
                4,
            ),
            Homr::piano(2, &[(150, 1), (400, 1)]),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &page)]).unwrap();
        assert_eq!(Homr::letters(&s.melody), "C5 D5 E5 F5");
        assert!(s.voicing.is_none());
        assert_eq!(s.systems.len(), 1);
        assert_eq!(
            Show::issues(&s),
            [
                (None, ImportIssue::AccompanimentLeftOut),
                (None, ImportIssue::UnsungLineLeftOut { page: 1, line: 1 }),
            ]
        );
    }

    #[test]
    fn solo_and_choir_and_open_score_come_together_on_two_staves() {
        // A page for each layout: a solo, four voices on four staves, and four
        // voices on two staves without the piano.
        let solo = Homr::page(&[
            Homr::part("G", 2, &[(100, &["C5 C5 C5 C5"])]),
            Homr::piano(2, &[(200, 1)]),
        ]);
        let open = Homr::page(&[
            Homr::part("G", 2, &[(100, &["D5 D5 D5 D5"])]),
            Homr::part("G", 2, &[(200, &["E5 A4 A4 A4"])]),
            Homr::part("G", 2, &[(300, &["F4 F4 F4 F4"])]),
            Homr::part("F", 2, &[(400, &["D3 D3 D3 D3"])]),
            Homr::piano(2, &[(500, 1)]),
        ]);
        let choir = Homr::page(&[
            Homr::part("G", 2, &[(100, &["E5 E5 E5 E5"])]),
            Homr::part("F", 2, &[(200, &["E3 E3 E3 E3"])]),
        ]);
        let pages = [(1, &*solo), (2, &*open), (3, &*choir)];
        let s = MusicXml::setting_from_pages(&pages).unwrap();
        // The alto goes above the soprano for one note, and stays the alto. The
        // tenor sounds an octave lower than its treble staff says. Who
        // does not sing the solo rests.
        assert_eq!(
            Homr::voices(&s),
            [
                "C5 C5 C5 C5 D5 D5 D5 D5 E5 E5 E5 E5",
                "C5 C5 C5 C5 E5 A4 A4 A4 E5 E5 E5 E5",
                "r:1/1 F3 F3 F3 F3 E3 E3 E3 E3",
                "r:1/1 D3 D3 D3 D3 E3 E3 E3 E3",
            ]
        );
        let systems: Vec<_> = s.systems.iter().map(|s| s.page).collect();
        assert_eq!(systems, [1, 2, 3]);
        let issues = Show::issues(&s);
        let gap = |i: &ImportIssue| matches!(i, ImportIssue::GapFilled { .. });
        assert!(!issues.iter().any(|(_, i)| gap(i)), "{issues:?}");
    }

    #[test]
    fn staves_that_homr_did_not_bracket_are_put_together() {
        // One part holds all: soprano and bass twice, the second time with a
        // piano. The low staff has its clef each time.
        let staves = [
            ("G", "C5 C5 C5 C5"),
            ("F", "C3 C3 C3 C3"),
            ("G", "D5 D5 D5 D5"),
            ("F", "D3 D3 D3 D3"),
        ];
        let mut part: String = staves
            .iter()
            .map(|(clef, notes)| {
                Homr::part(clef, 2, &[(100, &[notes])]).replacen(
                    "<attributes>",
                    &format!("{}<attributes>", Lines::LINE),
                    1,
                )
            })
            .collect();
        part += &Homr::piano(2, &[(500, 1)]).replacen(
            "<attributes>",
            &format!("{}<attributes>", Lines::LINE),
            1,
        );
        let s = MusicXml::setting_from_pages(&[(1, &Homr::page(&[part]))]).unwrap();
        assert_eq!(Homr::letters(&s.melody), "C5 C5 C5 C5 D5 D5 D5 D5");
        assert_eq!(
            Homr::letters(s.voicing.as_ref().unwrap().get(Voice::Bass).unwrap()),
            "C3 C3 C3 C3 D3 D3 D3 D3"
        );
        assert_eq!(s.systems.len(), 2);
    }

    #[test]
    fn a_line_with_more_systems_than_one_is_split() {
        // homr took the choir's two lines for one with four staves and a piano.
        let part = |clef, note: &str| Homr::part(clef, 2, &[(100, &[&[note; 4].join(" ")])]);
        let page = Homr::page(&[
            part("G", "C5"),
            part("F", "C3"),
            part("G", "D5"),
            part("F", "D3"),
            Homr::piano(2, &[(500, 1)]),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &page)]).unwrap();
        assert_eq!(Homr::letters(&s.melody), "C5 C5 C5 C5 D5 D5 D5 D5");
        assert_eq!(s.systems.len(), 2);
    }

    #[test]
    fn a_piano_without_its_brace_is_known_from_the_other_pages() {
        let solo = |note: &str| Homr::part("G", 2, &[(100, &[&[note; 4].join(" ")])]);
        let one = Homr::page(&[solo("C5"), Homr::piano(2, &[(200, 1)])]);
        let two = Homr::page(&[
            solo("D5"),
            solo("B4"),
            Homr::part("F", 2, &[(300, &["G2 G2 G2 G2"])]),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &one), (2, &two)]).unwrap();
        assert_eq!(Homr::letters(&s.melody), "C5 C5 C5 C5 D5 D5 D5 D5");
        assert!(s.voicing.is_none());
    }

    #[test]
    fn a_basses_solo_leaves_the_tune_silent() {
        let one = Homr::page(&[
            Homr::part("G", 2, &[(100, &["C5 C5 C5 C5"])]),
            Homr::part("F", 2, &[(200, &["C3 C3 C3 C3"])]),
            Homr::piano(2, &[(300, 1)]),
        ]);
        let two = Homr::page(&[
            Homr::part("F", 2, &[(100, &["D3 D3 D3 D3"])]),
            Homr::piano(2, &[(200, 1)]),
        ]);
        let s = MusicXml::setting_from_pages(&[(1, &one), (2, &two)]).unwrap();
        assert_eq!(
            Homr::voices(&s),
            ["C5 C5 C5 C5 r:1/1", "C3 C3 C3 C3 D3 D3 D3 D3"]
        );
    }

    #[test]
    fn a_key_change_counts_also_for_the_staves_that_are_silent() {
        // The choir comes in after the key change.
        let solo = Homr::part("G", 2, &[(100, &["C5 C5 C5 C5"]), (300, &["F5 F5 F5 F5"])])
            .replacen(
                Lines::LINE,
                &format!("{}<attributes>{}</attributes>", Lines::LINE, Lines::key(1)),
                1,
            );
        let one = Homr::page(&[solo, Homr::piano(2, &[(200, 1), (400, 1)])]);
        let choir = |clef, note: &str| {
            Homr::part(clef, 2, &[(100, &[&[note; 4].join(" ")])])
                .replace(&Lines::key(0), &Lines::key(1))
        };
        let two = Homr::page(&[choir("G", "G5"), choir("F", "G3")]);
        let s = MusicXml::setting_from_pages(&[(1, &one), (2, &two)]).unwrap();
        assert_eq!(
            Homr::letters(&s.melody),
            "C5 C5 C5 C5 F5 F5 F5 F5 G5 G5 G5 G5"
        );
        let issues = Show::issues(&s);
        let assumed = |i: &ImportIssue| matches!(i, ImportIssue::KeyAssumed { .. });
        assert!(!issues.iter().any(|(_, i)| assumed(i)), "{issues:?}");
    }

    #[test]
    fn a_page_with_another_number_of_staves_is_left_out() {
        let two = Homr::page(&[
            Homr::part("G", 2, &[(100, &["C5 C5 C5 C5"])]),
            Homr::part("F", 2, &[(200, &["C3 C3 C3 C3"])]),
        ]);
        let one = Homr::page(&[Homr::part("G", 2, &[(100, &["D5 D5 D5 D5"])])]);
        let s = MusicXml::setting_from_pages(&[(1, &two), (2, &one)]).unwrap();
        assert_eq!(Homr::letters(&s.melody), "C5 C5 C5 C5");
        assert!(Show::issues(&s).contains(&(None, ImportIssue::PageLeftOut { page: 2 })));
        let nothing = MusicXml::setting_from_pages(&[]);
        assert!(nothing.is_err());
    }

    #[test]
    fn a_missing_clef_on_the_top_staff_stays_treble_and_is_reported() {
        let (_, s) = Lines::low(0, &[&Lines::quarters("C3 C3 C3 C3")], &[(1, 1)]);
        assert_eq!(Show::melody(&s.melody), "C5:1/4 C5:1/4 C5:1/4 C5:1/4");
        assert!(Show::issues(&s).contains(&(
            Some(1),
            ImportIssue::ClefAssumed {
                staff: 1,
                bass: false
            }
        )));
    }

    #[test]
    fn a_key_signature_changes_the_right_letters() {
        for (fifths, letters) in [
            (1_i8, "F"),
            (2, "FC"),
            (7, "FCGDAEB"),
            (-1, "B"),
            (-3, "BEA"),
            (0, ""),
        ] {
            for i in 0..7 {
                let step = Step::from_index(i);
                let changed = letters.contains(&format!("{step:?}"));
                let expected = if changed { fifths.signum() } else { 0 };
                assert_eq!(
                    Reader::key_alter(fifths, step),
                    expected,
                    "{fifths} {step:?}"
                );
            }
        }
    }

    #[test]
    fn printed_systems_carry_their_page_and_measures() {
        let bar = Lines::quarters("C3 C3 C3 C3");
        let line = format!("{}{bar}", Lines::LINE);
        let page = format!("{}{bar}", Lines::PAGE);
        let (bass, s) = Lines::low(0, &[&bar, &line, &page, &line], &[(2, 4), (3, 2)]);
        let system = |page| PrintedSystem {
            page,
            measures: vec![Dur::whole()],
        };
        assert_eq!(s.systems, [1, 1, 2, 2].map(system));
        // Page 2, staff 4 is the last line. There is no page 3.
        assert!(bass.starts_with("C3:1/4"), "{bass}");
        assert!(bass.ends_with("E1:1/4"), "{bass}");
        assert!(
            Show::issues(&s).contains(&(None, ImportIssue::ClefUnplaced { page: 3, staff: 2 }))
        );
    }

    #[test]
    fn audiveris_names_the_sheet_and_system_of_every_line() {
        // Sheet 1 had no music, and the first system of sheet 2 went to another
        // file. So staff 3 of sheet 2 is the top staff here.
        let fields = "<identification><miscellaneous>\
             <miscellaneous-field name=\"source-file\">x.pdf</miscellaneous-field>\
             <miscellaneous-field name=\"source-sheet-2\">2</miscellaneous-field>\
             <miscellaneous-field name=\"source-sheet-3\">1</miscellaneous-field>\
             </miscellaneous></identification><part-list/>";
        let bar = Lines::quarters("C5 C5 C5 C5");
        let part = Xml::first(&Lines::key(0), &bar) + &Xml::bar(&format!("{}{bar}", Lines::PAGE));
        let xml = Xml::score(&[&part, &part]).replace("<part-list/>", fields);
        let missing = [MissingClef { page: 2, staff: 4 }];
        let s = MusicXml::setting_with_missing_clefs(&xml, &missing).unwrap();
        assert_eq!(s.systems.iter().map(|s| s.page).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(
            Show::voice(&s, Voice::Bass),
            "E3:1/4 E3:1/4 E3:1/4 E3:1/4 C5:1/4 C5:1/4 C5:1/4 C5:1/4"
        );
    }
}
