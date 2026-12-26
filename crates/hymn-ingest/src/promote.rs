//! Promotion: move the drafts of a hymn into `corpus/` after a person has
//! corrected them.
//!
//! The person says that the hymn is right; the machine only looks for what cannot
//! be right. It holds a hymn back while its check lists have entries, while words
//! and notes do not fit, or while a file of the same name is in the corpus. Every
//! file that goes in ends with an `x-reviewed` block: who, when, and from which
//! pages of which scan.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use hymn_kernel::codec::{CodecError, Yaml};
use hymn_kernel::hymn::alignment::AlignError;
use hymn_kernel::hymn::validate::Violation;
use hymn_kernel::hymn::{Hymn, HymnId, PairError, PairingPolicy, PairingRecord};
use hymn_kernel::text::meter::Meter;
use hymn_kernel::text::{HymnText, TextId};
use hymn_kernel::tune::{Arrangement, ArrangementId, ArrangementViolation, Tune, TuneId, Voice};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

use crate::error::IngestError;
use crate::manifest::HymnalManifest;
use crate::score::Golden;

/// The drafts of one hymn, and what keeps them out of the corpus.
#[derive(Debug)]
pub struct Promotion {
    corpus: PathBuf,
    problems: Vec<String>,
    /// The four files, with their paths below the corpus folder. Empty when a
    /// draft is missing or not readable.
    files: Vec<(PathBuf, String, Origin)>,
}

/// Where a draft comes from, out of its `x-draft` block.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Origin {
    hymnal: String,
    number: u32,
    scan_sha256: String,
    scan_pages: String,
    read_by: String,
    /// What a person still has to check.
    #[serde(default, skip_serializing)]
    check: Option<Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct WithDraftBlock {
    x_draft: Option<Origin>,
}

/// The `x-reviewed` block.
#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct Reviewed<'a> {
    reviewed_by: &'a str,
    date: &'a str,
    #[serde(flatten)]
    origin: &'a Origin,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct ReviewedBlock<'a> {
    x_reviewed: Reviewed<'a>,
}

/// The four files of a hymn, read from its drafts.
struct Drafts {
    text: (HymnText, Origin),
    tune: (Tune, Origin),
    arrangement: (Arrangement, Origin),
    pairing: Option<PairingRecord>,
}

impl Promotion {
    /// Read the drafts of hymn `number` below `incoming` and look for problems.
    /// Writes nothing.
    ///
    /// # Errors
    ///
    /// The corpus cannot be read. A bad draft is a problem, not an error.
    pub fn plan(
        manifest: &HymnalManifest,
        number: u32,
        incoming: &Path,
        corpus: &Path,
    ) -> Result<Promotion, IngestError> {
        let mut plan = Promotion {
            corpus: corpus.to_owned(),
            problems: Vec::new(),
            files: Vec::new(),
        };
        if Golden::load(corpus, &manifest.title)?
            .iter()
            .any(|hymn| hymn.number == number)
        {
            plan.problems
                .push(format!("No. {number} is in the corpus already"));
        }
        let folder = incoming.join(manifest.slug.as_str());
        let slug = format!("{}-{number:03}", manifest.slug.as_str());
        if let Some(drafts) = plan.read(&folder, &slug) {
            plan.look_at(drafts, &slug)?;
        }
        Ok(plan)
    }

    /// What a person has to do first, one sentence each. Empty when the hymn can
    /// go into the corpus.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Put the four files into the corpus. Returns their paths. The drafts stay
    /// where they are.
    ///
    /// # Errors
    ///
    /// There are [`problems`](Self::problems), or a file cannot be written. No
    /// file is overwritten, and after an error none of the new ones is left.
    pub fn write(&self, reviewed_by: &str, date: &str) -> Result<Vec<PathBuf>, IngestError> {
        if !self.problems.is_empty() {
            return Err(IngestError::BadDraft(self.problems.join("; ")));
        }
        let mut written = Vec::new();
        for (path, yaml, origin) in &self.files {
            let path = self.corpus.join(path);
            let block = ReviewedBlock {
                x_reviewed: Reviewed {
                    reviewed_by,
                    date,
                    origin,
                },
            };
            let done = serde_yaml_ng::to_string(&block)
                .map_err(|e| IngestError::BadDraft(e.to_string()))
                .and_then(|block| Self::create(&path, &(yaml.clone() + &block)));
            if let Err(e) = done {
                for path in &written {
                    // Best effort: the first error is the one to report.
                    let _ = std::fs::remove_file(path);
                }
                return Err(e);
            }
            written.push(path);
        }
        Ok(written)
    }

    /// Today's date (UTC), as `2026-12-24`.
    pub fn today() -> String {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self::date(seconds / (24 * 60 * 60))
    }

    /// The date that many days after 1 January 1970.
    fn date(days: u64) -> String {
        let is_leap =
            |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        let (mut year, mut day) = (1970, days);
        while day >= 365 + u64::from(is_leap(year)) {
            day -= 365 + u64::from(is_leap(year));
            year += 1;
        }
        let february = 28 + u64::from(is_leap(year));
        let mut month = 1;
        for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
            if day < length {
                break;
            }
            day -= length;
            month += 1;
        }
        format!("{year}-{month:02}-{:02}", day + 1)
    }

    /// Create a file that is not there yet.
    fn create(path: &Path, text: &str) -> Result<(), IngestError> {
        let io = |source| IngestError::Io {
            path: path.to_owned(),
            source,
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(io)?;
        }
        let mut file = std::fs::File::create_new(path).map_err(io)?;
        file.write_all(text.as_bytes()).map_err(|e| {
            let _ = std::fs::remove_file(path); // Half a file is worse than none.
            io(e)
        })
    }

    /// Read the drafts. What is missing or broken becomes a problem.
    fn read(&mut self, folder: &Path, slug: &str) -> Option<Drafts> {
        let text = self.draft(folder, &format!("texts/{slug}.yaml"), Yaml::text_from_str);
        let tune = self.draft(folder, &format!("tunes/{slug}.yaml"), Yaml::tune_from_str);
        let path = format!("arrangements/{slug}/{slug}.yaml");
        let arrangement = self.draft(folder, &path, Yaml::arrangement_from_str);
        // Only a hymn that needs splits or has no meter must have this one.
        let path = format!("pairings/{slug}.yaml");
        let before = self.problems.len();
        let pairing = folder
            .join(&path)
            .exists()
            .then(|| self.file(folder, &path, Yaml::pairing_from_str))
            .flatten();
        if self.problems.len() > before {
            return None;
        }
        Some(Drafts {
            text: text?,
            tune: tune?,
            arrangement: arrangement?,
            pairing: pairing.map(|(pairing, _)| pairing),
        })
    }

    fn file<T>(
        &mut self,
        folder: &Path,
        path: &str,
        parse: impl Fn(&str) -> Result<T, CodecError>,
    ) -> Option<(T, String)> {
        let full = folder.join(path);
        if !full.exists() {
            self.problems.push(format!(
                "{path} is not there (looked in {})",
                folder.display()
            ));
            return None;
        }
        let read = std::fs::read_to_string(&full)
            .map_err(|e| e.to_string())
            .and_then(|yaml| Ok((parse(&yaml).map_err(|e| e.to_string())?, yaml)));
        read.map_err(|e| self.problems.push(format!("{path}: {e}")))
            .ok()
    }

    /// A draft and where it comes from.
    fn draft<T>(
        &mut self,
        folder: &Path,
        path: &str,
        parse: impl Fn(&str) -> Result<T, CodecError>,
    ) -> Option<(T, Origin)> {
        let (value, yaml) = self.file(folder, path, parse)?;
        let origin = match serde_yaml_ng::from_str::<WithDraftBlock>(&yaml) {
            Ok(WithDraftBlock {
                x_draft: Some(origin),
            }) => origin,
            Ok(_) => {
                self.problems.push(format!(
                    "{path}: the x-draft block is gone; put it back, only its check list goes away"
                ));
                return None;
            }
            Err(e) => {
                self.problems.push(format!("{path}: x-draft: {e}"));
                return None;
            }
        };
        // The tune has the same list as the arrangement, and its notes come from
        // there.
        let part = if path.starts_with("texts/") {
            "words"
        } else {
            "music"
        };
        if !path.starts_with("tunes/") {
            for check in origin.check.iter().flatten() {
                let check = match check {
                    Value::String(check) => check.clone(),
                    // `measure 1: a hole` without quotes is not a string.
                    other => serde_yaml_ng::to_string(other).unwrap_or_default(),
                };
                self.problems
                    .push(format!("{part}, still to check: {}", check.trim_end()));
            }
        }
        Some((value, origin))
    }

    /// Give the hymn its names, look for problems, and make its files.
    fn look_at(&mut self, drafts: Drafts, slug: &str) -> Result<(), IngestError> {
        let Drafts {
            text: (mut text, text_origin),
            tune: (mut tune, tune_origin),
            arrangement: (mut arrangement, music_origin),
            pairing,
        } = drafts;
        // The corpus has one tune, sung by the soprano. Correcting it once is
        // enough.
        if let Some(soprano) = arrangement.part(Voice::Soprano) {
            tune.melody = soprano.clone();
        }

        // An id that a person has written stays; the draft's own is only a number.
        let named = |id: &str, name: &str| {
            if id == slug {
                Self::id_from(name)
            } else {
                id.to_owned()
            }
        };
        let text_id = named(text.id.as_str(), &text.incipit);
        let tune_id = named(tune.id.as_str(), tune.name.as_str());
        let maker = arrangement.arranger.first().or(tune.composer.first());
        let maker = maker.and_then(|credit| credit.name.split_whitespace().last());
        let maker = maker.map(Self::id_from).filter(|maker| !maker.is_empty());
        let maker = maker.unwrap_or_else(|| "satb".to_owned());
        let setting_id = named(arrangement.id.as_str(), &format!("{tune_id}-{maker}"));
        let hymn_id = format!("{text_id}-{maker}");
        let ids = (
            TextId::new(&text_id),
            TuneId::new(&tune_id),
            ArrangementId::new(&setting_id),
            HymnId::new(&hymn_id),
        );
        let (Ok(text_key), Ok(tune_key), Ok(setting_key), Ok(hymn_key)) = ids else {
            self.problems.push(format!(
                "no file name can be made of the incipit \"{}\" and the tune name \"{}\"",
                text.incipit,
                tune.name.as_str()
            ));
            return Ok(());
        };
        text.id = text_key;
        tune.id = tune_key;
        arrangement.id = setting_key;
        arrangement.tune = tune.id.clone();
        let (policy, splits) = pairing.map_or((PairingPolicy::Strict, Vec::new()), |p| {
            (p.policy, p.splits)
        });
        let record = PairingRecord {
            id: hymn_key,
            text: text.id.clone(),
            tune: tune.id.clone(),
            arrangement: arrangement.id.clone(),
            policy,
            splits,
        };

        let bad = |e: CodecError| IngestError::BadDraft(e.to_string());
        self.files = vec![
            (
                format!("texts/{text_id}.yaml").into(),
                Yaml::text_to_string(&text).map_err(bad)?,
                text_origin.clone(),
            ),
            (
                format!("tunes/{tune_id}.yaml").into(),
                Yaml::tune_to_string(&tune).map_err(bad)?,
                tune_origin,
            ),
            (
                format!("arrangements/{tune_id}/{setting_id}.yaml").into(),
                Yaml::arrangement_to_string(&arrangement).map_err(bad)?,
                music_origin.clone(),
            ),
            (
                format!("pairings/{hymn_id}.yaml").into(),
                Yaml::pairing_to_string(&record).map_err(bad)?,
                Origin {
                    read_by: format!("{}, {}", text_origin.read_by, music_origin.read_by),
                    ..music_origin
                },
            ),
        ];
        for (path, ..) in &self.files {
            if self.corpus.join(path).exists() {
                self.problems.push(format!(
                    "{} is in the corpus already; give the draft another name",
                    path.display()
                ));
            }
        }
        self.fit(text, tune, arrangement, record);
        Ok(())
    }

    /// Whether the words fit the notes, and the voices each other.
    fn fit(&mut self, text: HymnText, tune: Tune, arrangement: Arrangement, record: PairingRecord) {
        let before = self.problems.len();
        self.problems
            .extend(arrangement.check().iter().map(Self::music_problem));
        let capacity = tune.melody.lyric_capacity();
        if capacity.len() == 1 && text.stanzas.iter().any(|stanza| stanza.lines.len() > 1) {
            self.problems.push(
                "the music is one long phrase; start a new one where each verse line ends"
                    .to_owned(),
            );
            return; // Nothing can be counted before that.
        }
        let refrain = text.refrain.as_ref().map_or(0, |r| r.lines.len());
        // The refrain has the last phrases.
        let phrases = &capacity[..capacity.len().saturating_sub(refrain)];
        for (s, stanza) in text.stanzas.iter().enumerate() {
            let verse = s + 1;
            let lines = stanza.lines.len();
            if phrases.is_empty() || lines == 0 || !lines.is_multiple_of(phrases.len()) {
                self.problems.push(format!(
                    "verse {verse} has {lines} lines, but the music has {} phrases for it",
                    phrases.len()
                ));
                continue;
            }
            for (l, (line, notes)) in stanza.lines.iter().zip(phrases.iter().cycle()).enumerate() {
                let syllables = line.syllable_count();
                let is_split = record.splits.iter().any(|x| (x.stanza, x.line) == (s, l));
                if !is_split && syllables != usize::from(*notes) {
                    self.problems.push(format!(
                        "verse {verse}, line {} has {syllables} syllables, but the music has \
                         notes for {notes}",
                        l + 1
                    ));
                }
            }
        }
        if text.meter == Meter::Irregular && record.policy == PairingPolicy::Strict {
            let counts: Vec<String> = text
                .stanzas
                .first()
                .into_iter()
                .flat_map(|stanza| &stanza.lines)
                .map(|line| line.syllable_count().to_string())
                .collect();
            self.problems.push(format!(
                "the meter is Irregular; from verse 1 it is probably `meter: {}`",
                counts.join(".")
            ));
        }
        if self.problems.len() > before {
            return; // The rest would only say the same in other words.
        }
        let policy = record.policy;
        match Hymn::pair_with_splits(record.id, text, tune, arrangement, policy, record.splits) {
            Err(PairError::UnalignableStanza { stanza, detail }) => {
                self.problems.push(Self::word_problem(stanza, &detail));
            }
            Err(e) => self.problems.push(e.to_string()),
            Ok(hymn) => {
                for violation in hymn.validate() {
                    match violation {
                        // The lines were counted above, and a split line may
                        // differ from the meter. A forced pairing has its reason
                        // in the file.
                        Violation::Text(_) | Violation::ForcedPairing { .. } => {}
                        Violation::Arrangement(v) => self.problems.push(Self::music_problem(&v)),
                        Violation::Alignment { stanza, detail } => {
                            self.problems.push(Self::word_problem(stanza, &detail));
                        }
                        Violation::RightsIncoherent => self
                            .problems
                            .push("the rights of words and music are not of one kind".to_owned()),
                    }
                }
            }
        }
    }

    /// The kernel counts from 0, a hymnal from 1.
    fn word_problem(stanza: usize, detail: &AlignError) -> String {
        let verse = stanza + 1;
        match *detail {
            AlignError::RefrainSyllableCountMismatch {
                line,
                syllables,
                notes,
            } => format!(
                "refrain, line {} has {syllables} syllables, but the music has notes for {notes}",
                line + 1
            ),
            AlignError::SplitLineMissing { line } => {
                format!(
                    "a split names verse {verse}, line {}; there is none",
                    line + 1
                )
            }
            AlignError::SplitSyllableCountMismatch {
                line,
                syllables,
                counts,
            } => format!(
                "verse {verse}, line {}: the split has {counts} counts for {syllables} syllables",
                line + 1
            ),
            AlignError::SplitNoteCountMismatch { line, split, notes } => format!(
                "verse {verse}, line {}: the split has {split} notes, the music {notes}",
                line + 1
            ),
            AlignError::SplitShareUnanchored { line, syllable } => format!(
                "verse {verse}, line {}: syllable {} of the split has no note to share",
                line + 1,
                syllable + 1
            ),
            ref other => format!("verse {verse}: {other}"),
        }
    }

    fn music_problem(violation: &ArrangementViolation) -> String {
        match violation {
            ArrangementViolation::EmptyVoicing => "the arrangement has no voices".to_owned(),
            ArrangementViolation::PhraseCountMismatch {
                voice,
                expected,
                found,
            } => format!("the {voice} has {found} phrases, the top voice {expected}"),
            ArrangementViolation::DurationMismatch {
                voice,
                expected,
                found,
            } => format!(
                "the {voice} lasts {}/{}, the top voice {}/{}",
                found.num(),
                found.den(),
                expected.num(),
                expected.den()
            ),
            ArrangementViolation::DurationOverflow { voice } => {
                format!("the {voice} is too long to measure")
            }
            ArrangementViolation::PickupOutOfRange { pickup, time } => format!(
                "the pickup of {}/{} is not shorter than a bar of {}/{}",
                pickup.num(),
                pickup.den(),
                time.beats,
                time.unit
            ),
            ArrangementViolation::DoubleBarOutOfRange { after, phrases } => format!(
                "a double bar after phrase {after} is not between two of the {phrases} phrases"
            ),
        }
    }

    /// `"God’s dear Son"` as `gods-dear-son`.
    fn id_from(name: &str) -> String {
        let mut id = String::new();
        for c in name.to_lowercase().chars() {
            let plain = match c {
                'à'..='å' => 'a',
                'ç' => 'c',
                'è'..='ë' => 'e',
                'ì'..='ï' => 'i',
                'ñ' => 'n',
                'ò'..='ö' => 'o',
                'ù'..='ü' => 'u',
                '\'' | '’' | '‘' => continue,
                c => c,
            };
            if plain.is_ascii_alphanumeric() {
                id.push(plain);
            } else if !id.is_empty() && !id.ends_with('-') {
                id.push('-');
            }
        }
        id.trim_end_matches('-').to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::Golden;

    /// A folder with the drafts of one small hymn, all corrected, and a corpus.
    struct Fixture {
        dir: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Fixture {
        const SLUG: &'static str = "test-book-014";
        const RIGHTS: &'static str = "rights:\n  public-domain: pre-1931\n";
        const DRAFT: &'static str = "x-draft:\n  hymnal: test-book\n  number: 14\n  \
             scan-sha256: abc\n  scan-pages: 38-39\n  read-by: homr 1.0.0\n  check: []\n";
        /// Two phrases of two notes.
        const NOTES: &'static str = "\
             - - {pitch: G4, dur: '2'}\n  - {pitch: A4, dur: '2'}\n\
             - - {pitch: B4, dur: '2'}\n  - {pitch: G4, dur: '2'}\n";

        fn new(name: &str) -> Fixture {
            let dir = std::env::temp_dir()
                .join(format!("hymn-ingest-promote-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let f = Fixture { dir };
            for folder in ["texts", "tunes", "arrangements", "pairings"] {
                std::fs::create_dir_all(f.dir.join("corpus").join(folder)).unwrap();
            }
            let (slug, rights, draft) = (Self::SLUG, Self::RIGHTS, Self::DRAFT);
            let origin = "origin:\n- collection: A Book\n  year: 1871\n  page: No. 14\n";
            f.put(
                "texts/test-book-014.yaml",
                &format!(
                    "id: {slug}\nincipit: Ho-ly Child’s Noël\nlanguage: en\nmeter: 2.2\nstanzas:\n\
                     - - Ho-ly\n  - Child sleeps\n- - Sleep now\n  - A-men\n{origin}{rights}{draft}"
                )
                .replace("Ho-ly Child’s", "Holy Child’s"),
            );
            // The tune still has a wrong note: the arrangement counts.
            let old = Self::NOTES.replace("B4", "C5");
            f.put(
                "tunes/test-book-014.yaml",
                &format!(
                    "id: {slug}\nname: SMALL TUNE\nmelody:\n{old}{origin}{rights}{}",
                    draft.replace("[]", "\n  - the tune's list does not count")
                ),
            );
            let notes = Self::NOTES
                .replace("- -", "  - -")
                .replace("\n  - {", "\n    - {");
            f.put(
                "arrangements/test-book-014/test-book-014.yaml",
                &format!(
                    "id: {slug}\ntune: {slug}\nkey: G major\ntime: 4/4\nvoices:\n  soprano:\n\
                     {notes}arranger:\n- name: John Stainer\n{rights}{draft}"
                ),
            );
            f
        }

        fn path(&self, path: &str) -> PathBuf {
            self.dir.join("incoming/test-book").join(path)
        }

        fn put(&self, path: &str, text: &str) {
            let path = self.path(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        /// Change a draft, as a person does.
        fn edit(&self, path: &str, old: &str, new: &str) {
            let text = std::fs::read_to_string(self.path(path)).unwrap();
            assert!(text.contains(old), "{old} is not in {text}");
            self.put(path, &text.replace(old, new));
        }

        fn plan(&self) -> Promotion {
            let manifest = HymnalManifest::from_yaml(&format!(
                "{{slug: test-book, title: A Book, year: 1871, publisher: P, pd-basis: pre-1931, \
                 scan: {{origin: o, file: scan.pdf, pages: 50, sha256: {}}}}}",
                "a".repeat(64)
            ))
            .unwrap();
            let incoming = self.dir.join("incoming");
            Promotion::plan(&manifest, 14, &incoming, &self.dir.join("corpus")).unwrap()
        }

        fn corpus_files(&self) -> usize {
            ["texts", "tunes", "arrangements", "pairings"]
                .iter()
                .map(|folder| std::fs::read_dir(self.dir.join("corpus").join(folder)))
                .map(|dir| dir.unwrap().count())
                .sum()
        }
    }

    const TEXT: &str = "texts/test-book-014.yaml";
    const ARRANGEMENT: &str = "arrangements/test-book-014/test-book-014.yaml";

    #[test]
    fn a_checked_hymn_goes_into_the_corpus_under_its_own_name() {
        let f = Fixture::new("good");
        let plan = f.plan();
        assert_eq!(plan.problems(), [] as [String; 0]);
        assert_eq!(f.corpus_files(), 0, "a plan writes nothing");
        let written = plan.write("C. Day", "2026-12-24").unwrap();
        let corpus = f.dir.join("corpus");
        let names = [
            "texts/holy-childs-noel.yaml",
            "tunes/small-tune.yaml",
            "arrangements/small-tune/small-tune-stainer.yaml",
            "pairings/holy-childs-noel-stainer.yaml",
        ];
        assert_eq!(written, names.map(|name| corpus.join(name)));
        for path in &written {
            let yaml = std::fs::read_to_string(path).unwrap();
            assert!(yaml.contains("x-reviewed:\n  reviewed-by: C. Day\n  date: 2026-12-24\n"));
            assert!(yaml.contains("  number: 14\n"), "{yaml}");
            assert!(!yaml.contains("x-draft"), "{yaml}");
        }
        // The score finds it there, and the tune has the arrangement's notes.
        let golden = Golden::load(&corpus, "A Book").unwrap();
        assert_eq!(golden[0].number, 14);
        let tune = std::fs::read_to_string(&written[1]).unwrap();
        let tune = Yaml::tune_from_str(&tune).unwrap();
        assert_eq!(
            Some(&tune.melody),
            golden[0].arrangement.part(Voice::Soprano)
        );
        // The drafts stay, or the next run would make them again.
        assert!(f.path(TEXT).exists());
        // Once only.
        let problems = f.plan().problems().join("\n");
        assert!(
            problems.contains("No. 14 is in the corpus already"),
            "{problems}"
        );
    }

    #[test]
    fn what_is_still_to_check_holds_it_back() {
        let f = Fixture::new("open");
        f.edit(TEXT, "check: []", "check:\n  - verse 1 is one long line");
        f.edit(ARRANGEMENT, "check: []", "check:\n  - measure 1: hole");
        let plan = f.plan();
        assert_eq!(
            plan.problems(),
            [
                "words, still to check: verse 1 is one long line",
                "music, still to check: measure 1: hole",
            ]
        );
        assert!(plan.write("C. Day", "2026-12-24").is_err());
        assert_eq!(f.corpus_files(), 0);
        // An empty list, or none, is a list with everything done.
        f.edit(TEXT, "check:\n  - verse 1 is one long line", "check:");
        f.edit(ARRANGEMENT, "  check:\n  - measure 1: hole\n", "");
        assert_eq!(f.plan().problems(), [] as [String; 0]);
    }

    #[test]
    fn words_that_do_not_fit_the_notes_are_named_one_by_one() {
        let f = Fixture::new("words");
        f.edit(TEXT, "- - Ho-ly\n", "- - Ho-ly night\n");
        f.edit(TEXT, "  - A-men", "  - Amen");
        assert_eq!(
            f.plan().problems(),
            [
                "verse 1, line 1 has 3 syllables, but the music has notes for 2",
                "verse 2, line 2 has 1 syllables, but the music has notes for 2",
            ]
        );
        f.edit(TEXT, "  - Amen\n", "");
        let problems = f.plan().problems().join("\n");
        assert!(
            problems.contains("verse 2 has 1 lines, but the music has 2 phrases for it"),
            "{problems}"
        );
    }

    #[test]
    fn music_in_one_long_phrase_is_said_once() {
        let f = Fixture::new("long");
        f.edit(ARRANGEMENT, "  - - {pitch: B4", "    - {pitch: B4");
        assert_eq!(
            f.plan().problems(),
            ["the music is one long phrase; start a new one where each verse line ends"]
        );
    }

    #[test]
    fn an_id_that_a_person_wrote_is_kept() {
        let f = Fixture::new("id");
        f.edit(TEXT, "id: test-book-014", "id: holy-child");
        let written = f.plan().write("C. Day", "2026-12-24").unwrap();
        assert!(written[0].ends_with("texts/holy-child.yaml"));
        assert!(written[3].ends_with("pairings/holy-child-stainer.yaml"));
    }

    #[test]
    fn a_missing_meter_is_proposed() {
        let f = Fixture::new("meter");
        f.edit(TEXT, "meter: 2.2", "meter: Irregular");
        assert_eq!(
            f.plan().problems(),
            ["the meter is Irregular; from verse 1 it is probably `meter: 2.2`"]
        );
        // A person can say that it is irregular indeed.
        f.put(
            "pairings/test-book-014.yaml",
            "id: a\ntext: a\ntune: a\narrangement: a\npolicy: !force\n  reason: it has no meter\n",
        );
        assert_eq!(f.plan().problems(), [] as [String; 0]);
    }

    #[test]
    fn a_split_in_the_pairing_draft_is_used() {
        let f = Fixture::new("split");
        f.edit(TEXT, "  - A-men", "  - Ah");
        f.edit(TEXT, "meter: 2.2", "meter: Irregular");
        f.put(
            "pairings/test-book-014.yaml",
            "id: a\ntext: a\ntune: a\narrangement: a\npolicy: !force\n  reason: verse 2 is short\n\
             splits:\n- stanza: 2\n  line: 2\n  notes: [2]\n",
        );
        let plan = f.plan();
        assert_eq!(plan.problems(), [] as [String; 0]);
        let written = plan.write("C. Day", "2026-12-24").unwrap();
        let pairing = std::fs::read_to_string(&written[3]).unwrap();
        let pairing = Yaml::pairing_from_str(&pairing).unwrap();
        assert_eq!(pairing.splits[0].notes, [2]);
        assert_eq!(pairing.tune.as_str(), "small-tune");
    }

    #[test]
    fn music_that_does_not_hold_together_is_a_problem() {
        let f = Fixture::new("music");
        f.edit(
            ARRANGEMENT,
            "arranger:",
            "  bass:\n    - - {pitch: G3, dur: '1'}\n    - - {pitch: G3, dur: '2'}\narranger:",
        );
        let problems = f.plan().problems().join("\n");
        assert!(
            problems.contains("the bass lasts 3/2, the top voice 2/1"),
            "{problems}"
        );
    }

    #[test]
    fn nothing_in_the_corpus_is_overwritten() {
        let f = Fixture::new("taken");
        let taken = f.dir.join("corpus/tunes/small-tune.yaml");
        std::fs::write(&taken, "mine").unwrap();
        let plan = f.plan();
        assert_eq!(
            plan.problems(),
            ["tunes/small-tune.yaml is in the corpus already; give the draft another name"]
        );
        // A file that comes in between plan and write is safe too, and nothing
        // else stays behind.
        std::fs::remove_file(&taken).unwrap();
        let plan = f.plan();
        std::fs::write(&taken, "mine").unwrap();
        assert!(plan.write("C. Day", "2026-12-24").is_err());
        assert_eq!(std::fs::read_to_string(&taken).unwrap(), "mine");
        assert_eq!(f.corpus_files(), 1);
    }

    #[test]
    fn a_hymn_without_drafts_or_with_a_broken_one_says_so() {
        let f = Fixture::new("broken");
        f.edit(TEXT, "language: en", "langauge: en");
        let problems = f.plan().problems().join("\n");
        assert!(
            problems.starts_with("texts/test-book-014.yaml: "),
            "{problems}"
        );
        std::fs::remove_file(f.path(ARRANGEMENT)).unwrap();
        let problems = f.plan().problems().join("\n");
        assert!(
            problems.contains("arrangements/test-book-014/test-book-014.yaml is not there"),
            "{problems}"
        );
    }

    #[test]
    fn names_become_ids() {
        for (name, id) in [
            ("Come, tune your heart", "come-tune-your-heart"),
            ("God’s dear Son", "gods-dear-son"),
            ("In terrâ Pax -- 1", "in-terra-pax-1"),
            ("?!", ""),
        ] {
            assert_eq!(Promotion::id_from(name), id);
        }
    }

    #[test]
    fn days_become_dates() {
        for (days, date) in [
            (0, "1970-01-01"),
            (11_016, "2000-02-29"),
            (20_811, "2026-12-24"),
        ] {
            assert_eq!(Promotion::date(days), date);
        }
    }
}
