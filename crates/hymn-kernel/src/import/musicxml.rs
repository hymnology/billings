//! The MusicXML mapper, tuned to what Audiveris writes.
//!
//! It works in three steps:
//!
//! 1. [`Reader`] walks the XML and puts every note on a time grid, sorted by
//!    measure, staff and voice.
//! 2. [`StaffBar`] turns the voices of one staff in one measure into its lines.
//!    Voice numbers are not reliable: OMR opens a new voice whenever stems part,
//!    and leaves a hole where two voices share a stem or a note.
//! 3. [`Line`] joins the measures of one line and settles its ties and slurs.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use roxmltree::{Document, Node, ParsingOptions};

use super::{ImportError, ImportIssue, ImportNote, ImportedSetting};
use crate::tune::duration::{Dur, Key, Mode, TimeSig};
use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
use crate::tune::pitch::{Pitch, PitchClass, Step};
use crate::tune::{Voice, Voicing};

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
        // Audiveris writes a DOCTYPE line, which the parser refuses by default.
        // No external entity is ever fetched.
        let options = ParsingOptions {
            allow_dtd: true,
            ..ParsingOptions::default()
        };
        let doc = Document::parse_with_options(xml, options).map_err(|err| {
            let pos = err.pos();
            ImportError::new(
                format!("not readable as XML: {err}"),
                Some((pos.row as usize, pos.col as usize)),
            )
        })?;
        let root = doc.root_element();
        if !root.has_tag_name("score-partwise") {
            return Err(ImportError::new(
                format!(
                    "expected a score-partwise document, found <{}>",
                    root.tag_name().name()
                ),
                None,
            ));
        }
        Reader::read(root)?.into_setting()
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

/// One staff of the score: part index, then staff number inside the part. The
/// derived order is score order, top to bottom.
type StaffId = (usize, u32);

/// One note head on a stem.
#[derive(Clone, Copy)]
struct Head {
    pitch: Pitch,
    tie: bool,
    slurs: SlurEnds,
}

/// How many slurs start and stop at one place.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct SlurEnds {
    starts: usize,
    stops: usize,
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
                slurs: SlurEnds::default(),
            });
        }
    }
}

/// One event of one line, before ties and slurs are settled.
struct Item {
    start: u64,
    ticks: u64,
    /// `None` for a rest.
    head: Option<Head>,
    fermata: bool,
    slurs: SlurEnds,
}

/// One line of the score from start to end, with the measure of every item.
#[derive(Default)]
struct Line {
    items: Vec<(usize, Item)>,
}

impl Line {
    /// Slur roles, with every slur that has lost an end removed. Slurs inside a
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
        flags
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

/// Everything read from the file. Time is counted in ticks, `whole` to a whole
/// note, fine enough for every `<divisions>` in the file.
struct Reader {
    whole: u64,
    measures: Vec<Measure>,
    key: Option<Key>,
    time: Option<TimeSig>,
    notes: Vec<ImportNote>,
}

impl Reader {
    /// The beat units a tick grid must be able to express, besides the notes.
    const FINEST_BEAT: u64 = 128;

    fn read(root: Node<'_, '_>) -> Result<Reader, ImportError> {
        let mut reader = Reader {
            whole: Self::grid(root)?,
            measures: Vec::new(),
            key: None,
            time: None,
            notes: Vec::new(),
        };
        if root.descendants().any(|n| n.has_tag_name("lyric")) {
            reader.note(None, ImportIssue::LyricsIgnored);
        }
        for (part, node) in root
            .children()
            .filter(|n| n.has_tag_name("part"))
            .enumerate()
        {
            reader.part(part, node);
        }
        Ok(reader)
    }

    /// Ticks per whole note: the smallest grid that fits every `<divisions>`.
    fn grid(root: Node<'_, '_>) -> Result<u64, ImportError> {
        let mut whole = Self::FINEST_BEAT;
        for node in root.descendants().filter(|n| n.has_tag_name("divisions")) {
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
            self.measure(part, index, node, &mut divisions);
        }
    }

    fn measure(&mut self, part: usize, index: usize, node: Node<'_, '_>, divisions: &mut u32) {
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
                    self.attributes(index, child);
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
                    self.stem(part, index, child, (stem, stem.saturating_add(ticks)));
                }
                _ => {}
            }
        }
    }

    /// Put one `<note>` on the grid.
    fn stem(&mut self, part: usize, index: usize, node: Node<'_, '_>, (start, end): (u64, u64)) {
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
                pitch,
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
            stem_up: match MusicXml::text(node, "stem") {
                Some("up") => Some(true),
                Some("down") => Some(false),
                _ => None,
            },
            fermata: marks("fermata").next().is_some(),
        };

        let staff = (part, MusicXml::number(node, "staff").unwrap_or(1));
        let voice = MusicXml::text(node, "voice").unwrap_or("1");
        let voices = self.measures[index].staves.entry(staff).or_default();
        let at = voices
            .iter()
            .position(|(name, _)| name == voice)
            .unwrap_or_else(|| {
                voices.push((voice.to_string(), Track::default()));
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

    fn attributes(&mut self, index: usize, node: Node<'_, '_>) {
        for child in node.children().filter(Node::is_element) {
            match child.tag_name().name() {
                "key" => self.key(index, child),
                "time" => self.time(index, child),
                "transpose" => self.note(Some(index), ImportIssue::TransposingPart),
                _ => {}
            }
        }
    }

    fn key(&mut self, index: usize, node: Node<'_, '_>) {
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
        match self.key {
            None => {
                self.key = Some(key);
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
}
