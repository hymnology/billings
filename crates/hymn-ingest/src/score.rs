//! Measure the machine: compare drafts with the hymns of the same book that a
//! person has put into `corpus/`.
//!
//! The score counts what a person has to fix. Notes and words are compared in
//! their order, so a right note in the wrong place is not right. The score is a
//! number to report, not a test to pass.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use hymn_kernel::codec::{CodecError, Yaml};
use hymn_kernel::hymn::{Hymn, PairingRecord};
use hymn_kernel::text::{HymnText, Line, Syllable};
use hymn_kernel::tune::duration::{Dur, Mode};
use hymn_kernel::tune::melody::{Event, Melody, Phrase};
use hymn_kernel::tune::pitch::Pitch;
use hymn_kernel::tune::{Arrangement, Tune, Voice};

use crate::draft::Draft;
use crate::error::IngestError;
use crate::roman::Roman;

/// A hymn that a person has written down from the book.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Golden {
    /// Its number in the book.
    pub number: u32,
    /// The words.
    pub text: HymnText,
    /// The music.
    pub arrangement: Arrangement,
}

/// The corpus files of one hymn.
struct Entry {
    number: u32,
    text: HymnText,
    tune: Tune,
    arrangement: Arrangement,
    pairing: PairingRecord,
    /// The pairing's file.
    path: PathBuf,
}

impl Golden {
    /// The hymns in the corpus folder whose tune comes from `book`, by number.
    ///
    /// # Errors
    ///
    /// A corpus file cannot be read.
    pub fn load(corpus: &Path, book: &str) -> Result<Vec<Golden>, IngestError> {
        let entries = Self::entries(corpus, book)?.into_iter();
        Ok(entries
            .map(|entry| Golden {
                number: entry.number,
                text: entry.text,
                arrangement: entry.arrangement,
            })
            .collect())
    }

    /// The same hymns, each with its words laid under its notes.
    ///
    /// # Errors
    ///
    /// A corpus file cannot be read, or the parts of a hymn do not fit.
    pub fn hymns(corpus: &Path, book: &str) -> Result<Vec<(u32, Hymn)>, IngestError> {
        let entries = Self::entries(corpus, book)?.into_iter();
        entries
            .map(|entry| {
                let pairing = entry.pairing;
                let hymn = Hymn::pair_with_splits(
                    pairing.id,
                    entry.text,
                    entry.tune,
                    entry.arrangement,
                    pairing.policy,
                    pairing.splits,
                );
                let hymn = hymn.map_err(|e| IngestError::BadCorpusFile {
                    path: entry.path,
                    why: e.to_string(),
                })?;
                Ok((entry.number, hymn))
            })
            .collect()
    }

    fn entries(corpus: &Path, book: &str) -> Result<Vec<Entry>, IngestError> {
        let folder = corpus.join("pairings");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&folder).map_err(|e| Self::io(&folder, e))? {
            let path = entry.map_err(|e| Self::io(&folder, e))?.path();
            if path.extension().is_none_or(|e| e != "yaml") {
                continue;
            }
            let pairing = Self::read(&path, Yaml::pairing_from_str)?;
            let id = pairing.tune.as_str();
            let file = corpus.join("tunes").join(format!("{id}.yaml"));
            let tune = Self::read(&file, Yaml::tune_from_str)?;
            let number = tune
                .origin
                .iter()
                .filter(|source| source.collection == book)
                .find_map(|source| Self::number(source.page.as_deref()?));
            let Some(number) = number else {
                continue; // From another book.
            };
            let file = format!("{}.yaml", pairing.text.as_str());
            let text = Self::read(&corpus.join("texts").join(file), Yaml::text_from_str)?;
            let file = format!("{id}/{}.yaml", pairing.arrangement.as_str());
            let file = corpus.join("arrangements").join(file);
            found.push(Entry {
                number,
                text,
                arrangement: Self::read(&file, Yaml::arrangement_from_str)?,
                tune,
                pairing,
                path,
            });
        }
        found.sort_by_key(|g| g.number);
        Ok(found)
    }

    fn read<T>(
        path: &Path,
        parse: impl Fn(&str) -> Result<T, CodecError>,
    ) -> Result<T, IngestError> {
        let yaml = std::fs::read_to_string(path).map_err(|e| Self::io(path, e))?;
        parse(&yaml).map_err(|e| IngestError::BadCorpusFile {
            path: path.to_owned(),
            why: e.to_string(),
        })
    }

    fn io(path: &Path, source: std::io::Error) -> IngestError {
        IngestError::Io {
            path: path.to_owned(),
            source,
        }
    }

    /// The hymn number in `"No. VIII, p. 16"` or `"No. 8"`.
    fn number(page: &str) -> Option<u32> {
        let word = page.strip_prefix("No. ")?.split([',', ' ']).next()?;
        if let Ok(number) = word.parse() {
            return Some(number);
        }
        Roman::read(word)
    }
}

/// One step of laying what was read beside what is in the book.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// The two places belong together, right or not.
    Pair(usize, usize),
    /// This one of the book was not read.
    Missing(usize),
    /// Something was read that the book does not have. The number is that of the
    /// next one in the book.
    Extra(usize),
}

/// How well notes or words were read. All numbers count single notes or words.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tally {
    /// In the book.
    pub book: usize,
    /// Read right, in the right place.
    pub right: usize,
    /// Notes with the right pitch and another length.
    pub wrong_length: usize,
    /// Notes with another pitch, or other words.
    pub wrong: usize,
    /// Not read.
    pub missing: usize,
    /// Read, but not in the book.
    pub extra: usize,
    /// Notes in bars before or after the music of the corpus file. The book has
    /// preludes and second settings that the corpus leaves out.
    pub outside: usize,
}

impl Tally {
    /// How many single corrections make the reading right.
    pub fn fixes(&self) -> usize {
        self.wrong_length + self.wrong + self.missing + self.extra
    }

    fn add(&mut self, other: &Tally) {
        self.book += other.book;
        self.right += other.right;
        self.wrong_length += other.wrong_length;
        self.wrong += other.wrong;
        self.missing += other.missing;
        self.extra += other.extra;
        self.outside += other.outside;
    }

    /// Right ones of a hundred.
    fn percent(part: usize, whole: usize) -> usize {
        (part * 100 + whole / 2).checked_div(whole).unwrap_or(0)
    }

    /// What it costs to leave one out, on either side.
    const SKIP: usize = 2;

    /// The least to correct, in costs, for the first `i` of the book beside the
    /// first `j` that were read, as `costs[i][j]`. `cost` is 0 for equal ones.
    fn costs<T>(book: &[T], read: &[T], cost: impl Fn(&T, &T) -> usize) -> Vec<Vec<usize>> {
        let mut costs = vec![vec![0; read.len() + 1]; book.len() + 1];
        for i in 0..=book.len() {
            for j in 0..=read.len() {
                let mut best = if (i, j) == (0, 0) { 0 } else { usize::MAX };
                if i > 0 && j > 0 {
                    best = best.min(costs[i - 1][j - 1] + cost(&book[i - 1], &read[j - 1]));
                }
                if i > 0 {
                    best = best.min(costs[i - 1][j] + Self::SKIP);
                }
                if j > 0 {
                    best = best.min(costs[i][j - 1] + Self::SKIP);
                }
                costs[i][j] = best;
            }
        }
        costs
    }

    /// Lay `read` beside `book` with the least to correct.
    fn align<T>(book: &[T], read: &[T], cost: impl Fn(&T, &T) -> usize) -> Vec<Step> {
        let costs = Self::costs(book, read, &cost);
        let (mut i, mut j) = (book.len(), read.len());
        let mut steps = Vec::new();
        while (i, j) != (0, 0) {
            let now = costs[i][j];
            if i > 0 && j > 0 && now == costs[i - 1][j - 1] + cost(&book[i - 1], &read[j - 1]) {
                (i, j) = (i - 1, j - 1);
                steps.push(Step::Pair(i, j));
            } else if i > 0 && now == costs[i - 1][j] + Self::SKIP {
                i -= 1;
                steps.push(Step::Missing(i));
            } else {
                j -= 1;
                steps.push(Step::Extra(i));
            }
        }
        steps.reverse();
        steps
    }

    fn note_cost(book: &(Pitch, Dur), read: &(Pitch, Dur)) -> usize {
        match (book.0 == read.0, book.1 == read.1) {
            (true, true) => 0,
            (true, false) | (false, true) => 2,
            // Still one note to correct, and better than one lost and one added.
            (false, false) => 3,
        }
    }

    /// Compare one voice. Also returns the numbers of the book's notes that need
    /// a correction, or stand after a note that is too many.
    fn notes(book: &[(Pitch, Dur)], read: &[(Pitch, Dur)]) -> (Tally, BTreeSet<usize>) {
        let steps = Self::align(book, read, Self::note_cost);
        let tally = Self::count(book.len(), &steps, |i, j| {
            (book[i] == read[j], book[i].0 == read[j].0)
        });
        let bad = steps
            .iter()
            .filter_map(|step| match *step {
                Step::Pair(i, j) => (book[i] != read[j]).then_some(i),
                Step::Missing(i) | Step::Extra(i) => Some(i),
            })
            .collect();
        (tally, bad)
    }

    fn word_cost(book: &String, read: &String) -> usize {
        if book == read { 0 } else { 3 }
    }

    /// A word without capitals and punctuation.
    fn plain(word: &str) -> String {
        let letters = word.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    }

    /// Compare words. Capitals and punctuation do not count.
    fn words(book: &str, read: &str) -> Tally {
        let words = |text: &str| -> Vec<String> {
            let words = text.split_whitespace().map(Self::plain);
            words.filter(|word| !word.is_empty()).collect()
        };
        let (book, read) = (words(book), words(read));
        let steps = Self::align(&book, &read, Self::word_cost);
        Self::count(book.len(), &steps, |i, j| (book[i] == read[j], false))
    }

    /// `same` says whether a pair is right, and whether at least its pitch is.
    fn count(book: usize, steps: &[Step], same: impl Fn(usize, usize) -> (bool, bool)) -> Tally {
        let mut tally = Tally {
            book,
            ..Tally::default()
        };
        for step in steps {
            match *step {
                Step::Pair(i, j) => match same(i, j) {
                    (true, _) => tally.right += 1,
                    (false, true) => tally.wrong_length += 1,
                    (false, false) => tally.wrong += 1,
                },
                Step::Missing(_) => tally.missing += 1,
                Step::Extra(_) => tally.extra += 1,
            }
        }
        tally
    }
}

/// How many places where a line ends were found.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ends {
    /// In the book.
    pub book: usize,
    /// Found.
    pub right: usize,
    /// In the draft, where the book has none.
    pub extra: usize,
}

impl Ends {
    /// Compare the ends of lines that are given as lists. The last end of all is
    /// not counted: nobody can miss it.
    fn new<T>(book: &[Vec<T>], read: &[Vec<T>], cost: impl Fn(&T, &T) -> usize) -> Ends
    where
        T: Clone,
    {
        // The first item of each line but the first.
        let starts = |lines: &[Vec<T>]| -> BTreeSet<usize> {
            let mut at = 0;
            let mut starts = BTreeSet::new();
            for line in lines {
                at += line.len();
                starts.insert(at);
            }
            starts.remove(&0);
            starts.remove(&at);
            starts
        };
        let (ends, found) = (starts(book), starts(read));
        let steps = Tally::align(&book.concat(), &read.concat(), cost);
        let mut hit = BTreeSet::new();
        for step in steps {
            if let Step::Pair(i, j) = step {
                // The line's last item, or the next line's first.
                for (i, j) in [(i, j), (i + 1, j + 1)] {
                    if ends.contains(&i) && found.contains(&j) {
                        hit.insert(i);
                    }
                }
            }
        }
        Ends {
            book: ends.len(),
            right: hit.len(),
            extra: found.len().saturating_sub(hit.len()),
        }
    }

    fn add(self, other: Ends) -> Ends {
        Ends {
            book: self.book + other.book,
            right: self.right + other.right,
            extra: self.extra + other.extra,
        }
    }
}

impl fmt::Display for Ends {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let percent = Tally::percent(self.right, self.book);
        let (right, book, extra) = (self.right, self.book, self.extra);
        write!(f, "{right}/{book} ({percent}%), {extra} too many")
    }
}

/// How well one hymn was read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HymnScore {
    /// Its number in the book.
    pub number: u32,
    /// Its first line, from the corpus.
    pub title: String,
    /// There was a draft. Without one, everything counts as not read.
    pub has_draft: bool,
    /// The notes, voice by voice.
    pub voices: Vec<(Voice, Tally)>,
    /// Bars with notes in the book.
    pub bars: usize,
    /// Bars where every note of every voice is right.
    pub bars_right: usize,
    /// The words under the notes.
    pub first_verse: Tally,
    /// The words of the other verses.
    pub other_verses: Tally,
    /// The key signature is right; major or minor does not count.
    pub signature_right: bool,
    /// Line ends in the music.
    pub phrase_ends: Ends,
    /// Line ends in the first verse and the chorus.
    pub line_ends: Ends,
    /// Words of the other verses that were read right, and how many of them have
    /// the right number of syllables.
    pub syllables: (usize, usize),
    /// Major or minor is right too.
    pub key_right: bool,
    /// The time signature is right.
    pub time_right: bool,
    /// The upbeat has the right length.
    pub pickup_right: bool,
}

impl HymnScore {
    /// Compare a draft with the hymn in the corpus.
    pub fn new(golden: &Golden, draft: Option<&Draft>) -> HymnScore {
        let book = &golden.arrangement;
        let window = draft.map_or(0..0, |d| Self::window(book, d));
        let mut voices = Vec::new();
        // Bar number to whether it is right.
        let mut bars: BTreeMap<u64, bool> = BTreeMap::new();
        for (voice, melody) in book.voices.iter() {
            let notes = Self::notes(melody);
            let read = draft.map(|d| Self::read_bars(d, voice)).unwrap_or_default();
            let inside = &read[window.start.min(read.len())..window.end.min(read.len())];
            let inside: Vec<_> = inside.iter().flatten().copied().collect();
            let (mut tally, bad) = Tally::notes(&notes, &inside);
            tally.outside = read.iter().map(Vec::len).sum::<usize>() - inside.len();
            for (i, bar) in Self::bar_numbers(book, melody).into_iter().enumerate() {
                *bars.entry(bar).or_insert(true) &= !bad.contains(&i);
            }
            voices.push((voice, tally));
        }

        let text = &golden.text;
        // The book prints the refrain once, under the notes.
        let first = text.stanzas.iter().take(1).flat_map(|s| &s.lines);
        let refrain = text.refrain.iter().flat_map(|r| &r.lines);
        let first = Self::joined(first.chain(refrain));
        let others = Self::joined(text.stanzas.iter().skip(1).flat_map(|s| &s.lines));
        let (mut line_ends, mut syllables) = (Ends::default(), (0, 0));
        let (mut read_first, mut read_others) = (String::new(), String::new());
        if let Some((draft, text)) = draft.and_then(|d| Some((d, d.text.as_ref()?))) {
            let under_notes = usize::from(!draft.verses.under_notes.is_empty());
            let (a, b) = text.stanzas.split_at(under_notes);
            let refrain = text.refrain.iter().flat_map(|r| &r.lines);
            let lines: Vec<&Line> = a.iter().flat_map(|s| &s.lines).chain(refrain).collect();
            read_first = Self::joined(lines.iter().copied());
            read_others = Self::joined(b.iter().flat_map(|s| &s.lines));
            let book = golden.text.stanzas.iter().take(1).flat_map(|s| &s.lines);
            let book = book.chain(golden.text.refrain.iter().flat_map(|r| &r.lines));
            let (book, read) = (Self::word_lists(book), Self::word_lists(lines));
            line_ends = Ends::new(&book, &read, |a, b| Tally::word_cost(&a.0, &b.0));
            let book = golden.text.stanzas.iter().skip(1).flat_map(|s| &s.lines);
            let book = Self::word_lists(book).concat();
            let read = Self::word_lists(b.iter().flat_map(|s| &s.lines)).concat();
            for step in Tally::align(&book, &read, |a, b| Tally::word_cost(&a.0, &b.0)) {
                if let Step::Pair(i, j) = step
                    && book[i].0 == read[j].0
                {
                    syllables.0 += 1;
                    syllables.1 += usize::from(book[i].1 == read[j].1);
                }
            }
        }
        let phrase_ends = draft.map_or_else(Ends::default, |d| {
            let phrases = |arrangement: &Arrangement| -> Vec<Vec<(Pitch, Dur)>> {
                let top = arrangement.part(Voice::Soprano);
                let phrases = top.into_iter().flat_map(|melody| &melody.phrases);
                let one = |p: &Phrase| Self::notes(&Melody::new(vec![p.clone()]));
                phrases.map(one).collect()
            };
            Ends::new(&phrases(book), &phrases(&d.arrangement), Tally::note_cost)
        });

        let read = draft.map(|d| &d.arrangement);
        HymnScore {
            number: golden.number,
            title: text.incipit.clone(),
            has_draft: draft.is_some(),
            voices,
            bars: bars.len(),
            bars_right: bars.values().filter(|right| **right).count(),
            first_verse: Tally::words(&first, &read_first),
            other_verses: Tally::words(&others, &read_others),
            phrase_ends,
            line_ends,
            syllables,
            signature_right: read.is_some_and(|r| Self::signs(r) == Self::signs(book)),
            key_right: read.is_some_and(|r| r.key == book.key),
            time_right: read.is_some_and(|r| r.time == book.time),
            pickup_right: read.is_some_and(|r| r.pickup == book.pickup),
        }
    }

    /// All voices together.
    pub fn notes_total(&self) -> Tally {
        let mut total = Tally::default();
        for (_, tally) in &self.voices {
            total.add(tally);
        }
        total
    }

    /// Which of the hymn's three files need no correction of a note, a sign or a
    /// word: text, tune, arrangement.
    fn clean_files(&self) -> [bool; 3] {
        let clean = |t: &Tally| self.has_draft && t.fixes() + t.outside == 0;
        [
            clean(&self.first_verse) && clean(&self.other_verses),
            self.voices.first().is_some_and(|(_, tune)| clean(tune)),
            clean(&self.notes_total()) && self.key_right && self.time_right && self.pickup_right,
        ]
    }

    /// The bars of the draft that hold the music of the corpus. The book has
    /// preludes and second settings that the corpus leaves out. The cut is the
    /// same for all voices, and every note outside costs something: otherwise
    /// badly read ends would count as outside too.
    fn window(book: &Arrangement, draft: &Draft) -> Range<usize> {
        const OUTSIDE: usize = 1;
        let voices: Vec<_> = book
            .voices
            .iter()
            .map(|(voice, melody)| (Self::notes(melody), Self::read_bars(draft, voice)))
            .collect();
        let count = draft.systems.iter().map(|s| s.measures.len()).sum();
        let mut best = (usize::MAX, 0..count);
        for start in 0..count {
            // The costs of every end, summed over the voices.
            let mut ends = vec![0; count + 1];
            for (notes, bars) in &voices {
                let read: Vec<_> = bars[start..].iter().flatten().copied().collect();
                let before: usize = bars[..start].iter().map(Vec::len).sum();
                let costs = Tally::costs(notes, &read, Tally::note_cost);
                let mut inside = 0;
                for (end, sum) in ends.iter_mut().enumerate().skip(start) {
                    let outside = before + read.len() - inside;
                    *sum += costs[notes.len()][inside] + OUTSIDE * outside;
                    inside += bars.get(end).map_or(0, Vec::len);
                }
            }
            for (end, sum) in ends.into_iter().enumerate().skip(start) {
                if sum < best.0 {
                    best = (sum, start..end);
                }
            }
        }
        best.1
    }

    /// The notes of one voice of a draft, bar by bar as they were read.
    fn read_bars(draft: &Draft, voice: Voice) -> Vec<Vec<(Pitch, Dur)>> {
        let lengths: Vec<Dur> = draft
            .systems
            .iter()
            .flat_map(|s| s.measures.clone())
            .collect();
        let mut bars = vec![Vec::new(); lengths.len()];
        let Some(melody) = draft.arrangement.voices.get(voice) else {
            return bars;
        };
        let (mut now, mut bar) = (Dur::zero(), 0);
        for event in melody.phrases.iter().flat_map(|p| &p.events) {
            // The voices are filled with rests, so a bar ends where they say.
            while bar + 1 < bars.len() && Self::is_reached(lengths[bar], now) {
                (now, bar) = (Dur::zero(), bar + 1);
            }
            if let (Event::Note { pitch, dur, .. }, Some(bar)) = (event, bars.get_mut(bar)) {
                bar.push((*pitch, *dur));
            }
            now = now.checked_add(event.dur()).unwrap_or(now);
        }
        bars
    }

    /// `now` is at the end of a bar of this length.
    fn is_reached(length: Dur, now: Dur) -> bool {
        let (a, b) = (u64::from(now.num()), u64::from(now.den()));
        a * u64::from(length.den()) >= u64::from(length.num()) * b
    }

    /// The notes of a voice. Rests are left out: a rest that the reader put into
    /// a hole goes when the missing note is written in.
    fn notes(melody: &Melody) -> Vec<(Pitch, Dur)> {
        melody
            .phrases
            .iter()
            .flat_map(|p| &p.events)
            .filter_map(|event| match event {
                Event::Note { pitch, dur, .. } => Some((*pitch, *dur)),
                Event::Rest { .. } => None,
            })
            .collect()
    }

    /// The bar in which each note of a voice starts; the upbeat is bar 0.
    fn bar_numbers(arrangement: &Arrangement, melody: &Melody) -> Vec<u64> {
        // Time as a fraction of a whole note, not shortened.
        let fraction = |d: Dur| (u64::from(d.num()), u64::from(d.den()));
        let (bar, bar_den) = arrangement.time.bar().map_or((1, 1), fraction);
        let pickup = arrangement.pickup;
        let (up, up_den) = pickup.map_or((0, 1), fraction);
        let mut now = Some(Dur::zero());
        let mut numbers = Vec::new();
        for event in melody.phrases.iter().flat_map(|p| &p.events) {
            if let (Event::Note { .. }, Some((num, den))) = (event, now.map(fraction)) {
                let after_upbeat = (num * up_den).checked_sub(up * den);
                numbers.push(match after_upbeat {
                    Some(ticks) => 1 + ticks * bar_den / (den * up_den * bar).max(1),
                    None => 0,
                });
            }
            now = now.and_then(|t| t.checked_add(event.dur()));
        }
        numbers
    }

    /// Sharps, or flats below zero: minor keys count like their major ones.
    fn signs(arrangement: &Arrangement) -> i32 {
        let tonic = arrangement.key.tonic;
        // Letters by fifths: F C G D A E B, with C major as 0.
        let letter = (i32::from(tonic.step.index()) * 2 + 1).rem_euclid(7) - 1;
        let minor = if arrangement.key.mode == Mode::Minor {
            3
        } else {
            0
        };
        letter + 7 * i32::from(tonic.alter) - minor
    }

    /// The words of each line, with their number of syllables.
    fn word_lists<'a>(lines: impl IntoIterator<Item = &'a Line>) -> Vec<Vec<(String, usize)>> {
        let words = |line: &Line| -> Vec<(String, usize)> {
            let words = line.syllables.chunk_by(|_, next| !next.starts_word);
            let word = |parts: &[Syllable]| {
                let word: String = parts.iter().map(|s| s.text.as_str()).collect();
                (Tally::plain(&word), parts.len())
            };
            words.map(word).filter(|w| !w.0.is_empty()).collect()
        };
        lines.into_iter().map(words).collect()
    }

    fn joined<'a>(lines: impl Iterator<Item = &'a Line>) -> String {
        lines.map(Line::text).collect::<Vec<_>>().join(" ")
    }
}

/// The score of all hymns that are both in the corpus and in the run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Score {
    /// One for each hymn, by number.
    pub hymns: Vec<HymnScore>,
}

impl Score {
    /// Compare the drafts with the corpus. Every hymn of the corpus counts, with
    /// or without a draft; `only` leaves out those that the run did not reach.
    pub fn new(golden: &[Golden], drafts: &[Draft], only: impl Fn(u32) -> bool) -> Score {
        let hymns = golden
            .iter()
            .filter(|g| only(g.number))
            .map(|g| {
                let draft = drafts.iter().find(|d| d.segment.number == g.number);
                HymnScore::new(g, draft)
            })
            .collect();
        Score { hymns }
    }

    fn total(&self, of: impl Fn(&HymnScore) -> Tally) -> Tally {
        let mut total = Tally::default();
        for hymn in &self.hymns {
            total.add(&of(hymn));
        }
        total
    }
}

/// Markdown, so that it can go into a document as it is.
impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let share = |part, whole| format!("{part}/{whole} ({}%)", Tally::percent(part, whole));
        let right = |t: &Tally| share(t.right, t.book);
        writeln!(
            f,
            "| No. | Notes right | Notes to fix | Bars right | Verse 1 words | Other verses |"
        )?;
        writeln!(f, "|---|---|---|---|---|---|")?;
        let mut row = |name: &str, notes: Tally, bars: (usize, usize), words: [Tally; 2]| {
            writeln!(
                f,
                "| {name} | {} | {} | {} | {} | {} |",
                right(&notes),
                notes.fixes(),
                share(bars.0, bars.1),
                right(&words[0]),
                right(&words[1]),
            )
        };
        for h in &self.hymns {
            let name = if h.has_draft {
                h.number.to_string()
            } else {
                format!("{} (no draft)", h.number)
            };
            let bars = (h.bars_right, h.bars);
            row(
                &name,
                h.notes_total(),
                bars,
                [h.first_verse, h.other_verses],
            )?;
        }
        let notes = self.total(HymnScore::notes_total);
        let bars = self
            .hymns
            .iter()
            .fold((0, 0), |sum, h| (sum.0 + h.bars_right, sum.1 + h.bars));
        let words = [
            self.total(|h| h.first_verse),
            self.total(|h| h.other_verses),
        ];
        row("**All**", notes, bars, words)?;

        writeln!(
            f,
            "\n| Voice | Right | Wrong length | Wrong pitch | Lost | Too many |"
        )?;
        writeln!(f, "|---|---|---|---|---|---|")?;
        for voice in [Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass] {
            let t = self.total(|h| {
                let found = h.voices.iter().find(|(v, _)| *v == voice);
                found.map(|(_, t)| *t).unwrap_or_default()
            });
            writeln!(
                f,
                "| {voice} | {} | {} | {} | {} | {} |",
                right(&t),
                t.wrong_length,
                t.wrong,
                t.missing,
                t.extra
            )?;
        }

        let count = |is: fn(&HymnScore) -> bool| {
            let n = self.hymns.iter().filter(|h| is(h)).count();
            format!("{n} of {}", self.hymns.len())
        };
        writeln!(f)?;
        writeln!(f, "- Key signature right: {}", count(|h| h.signature_right))?;
        writeln!(f, "- Major or minor right too: {}", count(|h| h.key_right))?;
        writeln!(f, "- Time signature right: {}", count(|h| h.time_right))?;
        writeln!(f, "- Upbeat right: {}", count(|h| h.pickup_right))?;
        writeln!(
            f,
            "- Line ends found in the music: {}",
            self.hymns
                .iter()
                .fold(Ends::default(), |sum, h| sum.add(h.phrase_ends))
        )?;
        writeln!(
            f,
            "- Line ends found in verse 1: {}",
            self.hymns
                .iter()
                .fold(Ends::default(), |sum, h| sum.add(h.line_ends))
        )?;
        let (read, right) = self.hymns.iter().fold((0, 0), |sum, h| {
            (sum.0 + h.syllables.0, sum.1 + h.syllables.1)
        });
        writeln!(
            f,
            "- Words of the other verses with the right number of syllables: {}",
            share(right, read)
        )?;
        writeln!(
            f,
            "- Notes outside the corpus version (preludes, second settings), not \
             counted above: {}",
            notes.outside
        )?;
        let clean = |file: usize| {
            let n = self.hymns.iter().filter(|h| h.clean_files()[file]).count();
            format!("{n} of {}", self.hymns.len())
        };
        writeln!(
            f,
            "- Files that need no correction: texts {}, tunes {}, arrangements {}",
            clean(0),
            clean(1),
            clean(2)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::tests::Fixture as DraftFixture;
    use hymn_kernel::tune::Voicing;
    use hymn_kernel::tune::duration::TimeSig;
    use hymn_kernel::tune::melody::SlurFlag;
    use hymn_kernel::tune::pitch::{PitchClass, Step as Letter};

    struct Fixture;

    impl Fixture {
        /// `"C4/4 D4/2 r/4"`: a letter and octave, or a rest, then the length.
        fn melody(notes: &str) -> Melody {
            let event = |word: &str| {
                let (name, den) = word.split_once('/').unwrap();
                let dur = Dur::new(1, den.parse().unwrap()).unwrap();
                if name == "r" {
                    return Event::Rest { dur };
                }
                let index = "CDEFGAB".find(&name[..1]).unwrap();
                Event::Note {
                    pitch: Pitch {
                        step: Letter::from_index(i8::try_from(index).unwrap()),
                        alter: 0,
                        octave: name[1..].parse().unwrap(),
                    },
                    dur,
                    tie: false,
                    slur: SlurFlag::None,
                    fermata: false,
                }
            };
            Melody::new(vec![Phrase::new(
                notes.split_whitespace().map(event).collect(),
            )])
        }

        fn tally(book: &str, read: &str) -> Tally {
            let notes = |s| HymnScore::notes(&Self::melody(s));
            Tally::notes(&notes(book), &notes(read)).0
        }

        /// Book, right, wrong length, wrong, missing, extra, outside.
        fn numbers(t: Tally) -> [usize; 7] {
            [
                t.book,
                t.right,
                t.wrong_length,
                t.wrong,
                t.missing,
                t.extra,
                t.outside,
            ]
        }

        /// A draft, and a corpus hymn that is just like it.
        fn pair() -> (Golden, Draft) {
            let mut draft = DraftFixture::draft(&[
                "8 Good\n1. Good Chris-tian men, re-joice With heart, and soul\n",
                "2.\nGood Christian men, rejoice\nWith heart, and soul, and voice;\nJoy! Joy!\n",
            ]);
            draft.arrangement.voices = Voicing::new()
                .with(
                    Voice::Soprano,
                    Self::melody("C5/4 D5/4 E5/4 F5/4 G5/4 A5/4 B5/4 C5/4 D5/4"),
                )
                .with(Voice::Bass, Self::melody("r/4 C3/2 D3/4 E3/2 F3/4 G3/2"));
            let golden = Golden {
                number: 8,
                text: draft.text.clone().unwrap(),
                arrangement: draft.arrangement.clone(),
            };
            (golden, draft)
        }
    }

    #[test]
    fn notes_are_compared_in_their_order() {
        let book = "C4/4 D4/4 E4/4 F4/4";
        for (read, expected) in [
            (book, [4, 4, 0, 0, 0, 0, 0]),
            // One lost note does not make the ones after it wrong.
            ("C4/4 E4/4 F4/4", [4, 3, 0, 0, 1, 0, 0]),
            ("C4/4 D4/4 G4/4 E4/4 F4/4", [4, 4, 0, 0, 0, 1, 0]),
            ("C4/4 D4/8 E4/4 F4/4", [4, 3, 1, 0, 0, 0, 0]),
            ("C4/4 B4/4 E4/4 F4/4", [4, 3, 0, 1, 0, 0, 0]),
            // Pitch and length wrong: still one note to correct.
            ("C4/4 B4/8 E4/4 F4/4", [4, 3, 0, 1, 0, 0, 0]),
            // The same notes, but in another order.
            ("C4/4 E4/4 D4/4 F4/4", [4, 2, 0, 2, 0, 0, 0]),
            // Rests are no notes.
            ("C4/4 r/4 D4/4 E4/4 F4/4", [4, 4, 0, 0, 0, 0, 0]),
            ("G3/1 C4/4 D4/4 E4/4 F4/4 G3/1", [4, 4, 0, 0, 0, 2, 0]),
            ("", [4, 0, 0, 0, 4, 0, 0]),
        ] {
            let tally = Fixture::tally(book, read);
            assert_eq!(Fixture::numbers(tally), expected, "{read}");
        }
    }

    #[test]
    fn words_are_compared_without_capitals_and_punctuation() {
        let tally = Tally::words(
            "News! News! Jesus Christ is born to-day: heav'nly door",
            "News news, Jesus Chrst born today heav’nly noise door |",
        );
        assert_eq!(Fixture::numbers(tally), [9, 7, 0, 1, 1, 1, 0]);
        assert_eq!(tally.fixes(), 3);
        // Nothing is free at the ends of a text.
        assert_eq!(Tally::words("a b", "x a b y").extra, 2);
    }

    #[test]
    fn an_equal_draft_is_all_right() {
        let (golden, draft) = Fixture::pair();
        let score = HymnScore::new(&golden, Some(&draft));
        let notes = score.notes_total();
        assert_eq!((notes.book, notes.right, notes.fixes()), (14, 14, 0));
        assert_eq!((score.bars, score.bars_right), (3, 3));
        assert_eq!(score.first_verse.right, score.first_verse.book);
        assert_eq!(score.other_verses.book, 12);
        assert_eq!(score.other_verses.right, 12);
        assert_eq!(score.syllables, (12, 12));
        assert_eq!((score.line_ends.book, score.line_ends.right), (1, 1));
        assert!(score.key_right && score.signature_right && score.time_right);
        assert!(score.pickup_right);
        assert_eq!(score.clean_files(), [true; 3]);
    }

    #[test]
    fn line_ends_are_found_by_what_stands_beside_them() {
        let lines = |text: &str| -> Vec<Vec<char>> {
            text.split('/').map(|line| line.chars().collect()).collect()
        };
        for (read, right, extra) in [
            ("abc/def/gh", 2, 0),
            ("abcdefgh", 0, 0),
            ("ab/cdef/gh", 1, 1),
            // A line's last item was not read, or its next one.
            ("ab/def/h", 2, 0),
            ("ab/c/def/gh", 2, 1),
            ("", 0, 0),
        ] {
            let cost = |a: &char, b: &char| if a == b { 0 } else { 3 };
            let ends = Ends::new(&lines("abc/def/gh"), &lines(read), cost);
            let expected = Ends {
                book: 2,
                right,
                extra,
            };
            assert_eq!(ends, expected, "{read}");
        }
    }

    #[test]
    fn one_wrong_bass_note_spoils_its_bar_and_the_arrangement_only() {
        let (golden, mut draft) = Fixture::pair();
        let soprano = draft.arrangement.voices.get(Voice::Soprano).unwrap();
        draft.arrangement.voices = Voicing::new()
            .with(Voice::Soprano, soprano.clone())
            .with(Voice::Bass, Fixture::melody("C3/2 D3/4 E3/2 G3/4 G3/2"));
        let score = HymnScore::new(&golden, Some(&draft));
        assert_eq!(score.notes_total().fixes(), 1);
        assert_eq!((score.bars, score.bars_right), (3, 2));
        assert_eq!(score.clean_files(), [true, true, false]);
    }

    #[test]
    fn a_note_too_many_spoils_the_bar_it_stands_in() {
        let (golden, mut draft) = Fixture::pair();
        let bass = draft.arrangement.voices.get(Voice::Bass).unwrap();
        draft.arrangement.voices = Voicing::new()
            .with(
                Voice::Soprano,
                Fixture::melody("C5/4 D5/4 E5/4 F5/4 C4/8 G5/4 A5/4 B5/4 C5/4 D5/4"),
            )
            .with(Voice::Bass, bass.clone());
        let score = HymnScore::new(&golden, Some(&draft));
        assert_eq!(score.notes_total().extra, 1);
        assert_eq!((score.bars, score.bars_right), (3, 2));
    }

    #[test]
    fn whole_bars_outside_the_corpus_version_do_not_count() {
        let (golden, mut draft) = Fixture::pair();
        // A bar of prelude and a bar of another setting, in all voices.
        let quarter = |n| Dur::new(n, 4).unwrap();
        draft.systems[0].measures = vec![quarter(3); 5];
        draft.arrangement.voices = Voicing::new()
            .with(
                Voice::Soprano,
                Fixture::melody(
                    "A3/4 A3/4 A3/4 C5/4 D5/4 E5/4 F5/4 G5/4 A5/4 B5/4 C5/4 D5/4 B3/4 B3/4 B3/4",
                ),
            )
            .with(
                Voice::Bass,
                Fixture::melody("r/4 A2/2 r/4 C3/2 D3/4 E3/2 F3/4 G3/2 B2/4 B2/2"),
            );
        let notes = HymnScore::new(&golden, Some(&draft)).notes_total();
        assert_eq!((notes.right, notes.fixes(), notes.outside), (14, 0, 9));
    }

    #[test]
    fn one_voice_cannot_hide_its_mistakes_outside() {
        let (golden, mut draft) = Fixture::pair();
        let quarter = |n| Dur::new(n, 4).unwrap();
        draft.systems[0].measures = vec![quarter(3); 3];
        let soprano = draft.arrangement.voices.get(Voice::Soprano).unwrap();
        // The bass lost its last bar's note and has two wrong ones there.
        draft.arrangement.voices = Voicing::new().with(Voice::Soprano, soprano.clone()).with(
            Voice::Bass,
            Fixture::melody("r/4 C3/2 D3/4 E3/2 A2/4 A2/4 A2/4"),
        );
        let notes = HymnScore::new(&golden, Some(&draft)).notes_total();
        assert_eq!((notes.outside, notes.fixes()), (0, 3));
    }

    #[test]
    fn a_wrong_mode_is_not_a_wrong_signature() {
        let (mut golden, draft) = Fixture::pair();
        // The draft is in G major.
        golden.arrangement.key.tonic.step = Letter::E;
        golden.arrangement.key.mode = Mode::Minor;
        golden.arrangement.time = TimeSig { beats: 6, unit: 8 };
        golden.arrangement.pickup = Dur::new(1, 4);
        let score = HymnScore::new(&golden, Some(&draft));
        assert!(score.signature_right && !score.key_right);
        assert!(!score.time_right && !score.pickup_right);
        assert_eq!(score.clean_files(), [true, true, false]);
        // With an upbeat of a quarter, 3/4 of music and a bit more make bar 1.
        assert_eq!(
            HymnScore::bar_numbers(
                &golden.arrangement,
                &Fixture::melody("C4/4 C4/4 C4/4 C4/4 C4/4")
            ),
            [0, 1, 1, 1, 2]
        );
    }

    #[test]
    fn signs_count_sharps_and_flats() {
        let (golden, _) = Fixture::pair();
        for (step, alter, mode, expected) in [
            (Letter::C, 0, Mode::Major, 0),
            (Letter::F, 0, Mode::Major, -1),
            (Letter::E, -1, Mode::Major, -3),
            (Letter::A, 0, Mode::Major, 3),
            (Letter::E, 0, Mode::Minor, 1),
            (Letter::F, 1, Mode::Minor, 3),
        ] {
            let mut arrangement = golden.arrangement.clone();
            arrangement.key.tonic = PitchClass { step, alter };
            arrangement.key.mode = mode;
            assert_eq!(HymnScore::signs(&arrangement), expected);
        }
    }

    #[test]
    fn a_hymn_without_a_draft_counts_as_not_read() {
        let (golden, draft) = Fixture::pair();
        let other = Golden {
            number: 9,
            ..golden.clone()
        };
        let far = Golden {
            number: 70,
            ..golden.clone()
        };
        let score = Score::new(&[golden, other, far], &[draft], |number| number < 10);
        assert_eq!(score.hymns.len(), 2);
        let lost = &score.hymns[1];
        assert_eq!(lost.notes_total().missing, 14);
        assert_eq!((lost.bars_right, lost.clean_files()), (0, [false; 3]));
        let shown = score.to_string();
        for part in [
            "| 8 | 14/14 (100%) | 0 | 3/3 (100%) |",
            "| 9 (no draft) | 0/14 (0%) | 14 | 0/3 (0%) |",
            "| **All** | 14/28 (50%) | 14 | 3/6 (50%) |",
            "| bass | 5/10 (50%) | 0 | 0 | 5 | 0 |",
            "- Time signature right: 1 of 2\n",
            "texts 1 of 2, tunes 1 of 2, arrangements 1 of 2",
        ] {
            assert!(shown.contains(part), "{part}\n{shown}");
        }
    }

    #[test]
    fn number_reads_roman_and_plain_numbers() {
        for (page, expected) in [
            ("No. VIII, p. 16", Some(8)),
            ("No. IX, p. 18", Some(9)),
            ("No. XLIV", Some(44)),
            ("No. LXX, p. 1", Some(70)),
            ("No. 8, scan pages 22-23", Some(8)),
            ("p. 16", None),
            ("No. Q", None),
            ("No. ", None),
        ] {
            assert_eq!(Golden::number(page), expected, "{page}");
        }
    }

    #[test]
    fn load_names_a_broken_corpus_file() {
        let dir = std::env::temp_dir().join(format!("hymn-ingest-score-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pairings")).unwrap();
        std::fs::write(dir.join("pairings/bad.yaml"), "id: [").unwrap();
        let err = Golden::load(&dir, "A Book").unwrap_err().to_string();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(err.contains("bad.yaml"), "{err}");
    }
}
