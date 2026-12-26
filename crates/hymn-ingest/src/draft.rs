//! The Map stage: turn what was read of one hymn into candidate corpus files.
//!
//! A draft is a guess that a person must correct. It says so itself: every file
//! ends with an `x-draft` block that names the book, the scan, the pages and the
//! programs, and lists what to check. The corpus codec skips `x-` keys, so a
//! draft is a valid corpus file.

use std::path::PathBuf;

use hymn_kernel::codec::Yaml;
use hymn_kernel::common::{CreditRole, Rights, SourceRef};
use hymn_kernel::import::{ImportIssue, ImportNote, ImportedSetting};
use hymn_kernel::text::meter::Meter;
use hymn_kernel::text::{HymnText, Language, TextAttribution, TextId};
use hymn_kernel::tune::duration::{Dur, Key, Mode, TimeSig};
use hymn_kernel::tune::pitch::{PitchClass, Step};
use hymn_kernel::tune::{
    Arrangement, ArrangementId, PrintedSystem, Tune, TuneId, TuneName, Voice, Voicing,
};
use serde::Serialize;

use crate::error::IngestError;
use crate::index::IndexEntry;
use crate::lyrics::Lyrics;
use crate::manifest::HymnalManifest;
use crate::phrases::PhraseCutter;
use crate::segment::Segment;
use crate::verses::Verses;

/// One hymn as the machine read it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Draft {
    /// The hymn's place in the scan.
    pub segment: Segment,
    /// The words. `None` when none were readable.
    pub text: Option<HymnText>,
    /// The tune: the top voice.
    pub tune: Tune,
    /// All the voices.
    pub arrangement: Arrangement,
    /// The printed lines of the music. Their pages count from the hymn's first.
    pub systems: Vec<PrintedSystem>,
    /// The words as they were found, for the review page.
    pub verses: Verses,
    /// What to check in the music, one sentence each.
    pub music_checks: Vec<String>,
    /// What to check in the words.
    pub word_checks: Vec<String>,
    /// The hymn has a piano or organ part, so it is more than four voices. Such
    /// drafts are rough, and checking them can wait.
    pub is_alpha: bool,
    source: Source,
}

/// Where the drafts of one run come from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Source {
    /// The hymnal's id.
    pub hymnal: String,
    /// The hash of the scan file.
    pub scan_sha256: String,
    /// The program that read the words, with its version.
    pub words_by: String,
    /// The program that read the music, with its version.
    pub music_by: String,
}

/// The `x-draft` block.
#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct DraftNote<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'a str>,
    hymnal: &'a str,
    number: u32,
    scan_sha256: &'a str,
    scan_pages: String,
    read_by: &'a str,
    check: &'a [String],
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct DraftBlock<'a> {
    x_draft: DraftNote<'a>,
}

impl Draft {
    /// Put a draft together from the music and the words of one hymn.
    ///
    /// # Errors
    ///
    /// The manifest's `pd-basis` is not readable, or its slug makes no id.
    pub fn new(
        manifest: &HymnalManifest,
        source: &Source,
        segment: &Segment,
        setting: ImportedSetting,
        verses: Verses,
    ) -> Result<Draft, IngestError> {
        let bad = |e: &dyn std::fmt::Display| IngestError::BadDraft(e.to_string());
        let rights = Rights::PublicDomain {
            basis: Yaml::pd_basis_from_str(&manifest.pd_basis).map_err(|e| bad(&e))?,
        };
        let origin = vec![SourceRef {
            collection: manifest.title.clone(),
            year: i16::try_from(manifest.year).ok(),
            page: Some(format!(
                "No. {}, scan pages {}",
                segment.number,
                Self::pages(segment)
            )),
        }];
        // The number, not the title: OCR misreads titles, and a person renames
        // the hymn anyway.
        let slug = format!("{}-{:03}", manifest.slug.as_str(), segment.number);

        let is_alpha = Self::has_accompaniment(&setting);
        let mut music_checks = Vec::new();
        let time = setting.time.unwrap_or_else(|| {
            let time = Self::likely_time(&setting.systems);
            music_checks.push(format!(
                "time signature not read; {}/{} taken from the length of the bars",
                time.beats, time.unit
            ));
            time
        });
        let key = setting.key.unwrap_or_else(|| {
            music_checks.push("key signature not read; C major assumed".to_owned());
            Key {
                tonic: PitchClass {
                    step: Step::C,
                    alter: 0,
                },
                mode: Mode::Major,
            }
        });
        let lyrics = Lyrics::new(&verses);
        let mut voices = setting
            .voicing
            .unwrap_or_else(|| Voicing::new().with(Voice::Soprano, setting.melody.clone()));
        // With a piano, the lines of the words are too rough to help.
        let cut = if is_alpha {
            None
        } else {
            PhraseCutter::cut(&voices, &lyrics.lengths, time.bar())
        };
        if let Some(cut) = cut {
            music_checks.push(format!(
                "the program cut the music into {} phrases, one for each line of words; check \
                 where they end",
                cut.iter().next().map_or(0, |(_, m)| m.phrases.len())
            ));
            voices = cut;
        } else {
            music_checks
                .push("the music is one long phrase; split it where the verse lines end".into());
        }
        let melody = voices.get(Voice::Soprano).cloned();
        let melody = melody.unwrap_or(setting.melody);
        music_checks.push("the tune has the hymn's title; give it its own name".into());
        music_checks.extend(Self::grouped(&setting.notes));

        let word_checks = Self::word_checks(&verses, &lyrics);
        let title = segment.title.trim().trim_end_matches(['.', ',']).to_owned();
        let text = HymnText {
            id: TextId::new(&slug).map_err(|e| bad(&e))?,
            incipit: title.clone(),
            title: None,
            language: Language::new("en"),
            meter: Meter::Irregular,
            stanzas: lyrics.stanzas,
            refrain: lyrics.refrain,
            attribution: TextAttribution::default(),
            origin: origin.clone(),
            topics: Vec::new(),
            scripture: Vec::new(),
            rights: rights.clone(),
        };
        let tune = TuneId::new(&slug).map_err(|e| bad(&e))?;
        Ok(Draft {
            segment: segment.clone(),
            text: (!text.stanzas.is_empty()).then_some(text),
            tune: Tune {
                id: tune.clone(),
                name: TuneName::new(title.to_uppercase()),
                melody,
                composer: Vec::new(),
                origin,
                rights: rights.clone(),
            },
            arrangement: Arrangement {
                id: ArrangementId::new(&slug).map_err(|e| bad(&e))?,
                tune,
                key,
                time,
                pickup: setting.pickup,
                voices,
                double_bars: Vec::new(),
                arranger: Vec::new(),
                rights,
            },
            systems: setting.systems,
            verses,
            music_checks,
            word_checks,
            is_alpha,
            source: source.clone(),
        })
    }

    /// Take the first line, the title, the page and the people from the book's
    /// index. The index is in plain print, and OCR reads it far better than the
    /// titles above the hymns.
    pub fn name_from(&mut self, entry: &IndexEntry) {
        // Without the printed page, the pages of the scan stay the better help.
        let place = entry.page.map(|_| entry.place());
        let texts = self.text.iter_mut().flat_map(|text| &mut text.origin);
        for source in texts.chain(&mut self.tune.origin) {
            source.page = place.clone().or(source.page.take());
        }
        let title = entry.title.as_ref().unwrap_or(&entry.first_line);
        if !title.is_empty() {
            self.tune.name = TuneName::new(title.to_uppercase());
        }
        if let Some(text) = &mut self.text {
            if !entry.first_line.is_empty() {
                text.incipit.clone_from(&entry.first_line);
            }
            text.title.clone_from(&entry.title);
            text.attribution.credits = entry.word_credits();
        }
        let (composer, arranger) = entry
            .air_credits()
            .into_iter()
            .partition(|credit| credit.role == CreditRole::Composer);
        self.tune.composer = composer;
        self.arrangement.arranger = arranger;
        self.word_checks.push(format!(
            "the book's index says of the words: \"{}\"; complete the names and add the years",
            entry.words
        ));
        self.music_checks.push(format!(
            "the book's index says of the tune: \"{}\"; complete the names, add the years, and \
             name the arranger",
            entry.air
        ));
    }

    /// The draft's files, with their paths below the drafts folder. The layout is
    /// that of `corpus/`.
    ///
    /// # Errors
    ///
    /// The codec cannot write one of them.
    pub fn files(&self) -> Result<Vec<(PathBuf, String)>, IngestError> {
        let bad = |e: &dyn std::fmt::Display| IngestError::BadDraft(e.to_string());
        let slug = self.tune.id.as_str();
        let name = format!("{slug}.yaml");
        let mut files = Vec::new();
        let mut add = |folder: PathBuf, yaml: String, read_by: &str, check: &[String]| {
            let block = DraftBlock {
                x_draft: DraftNote {
                    status: self.is_alpha.then_some("alpha"),
                    hymnal: &self.source.hymnal,
                    number: self.segment.number,
                    scan_sha256: &self.source.scan_sha256,
                    scan_pages: Self::pages(&self.segment),
                    read_by,
                    check,
                },
            };
            let block = serde_yaml_ng::to_string(&block).map_err(|e| bad(&e))?;
            files.push((folder.join(&name), yaml + &block));
            Ok::<_, IngestError>(())
        };
        if let Some(text) = &self.text {
            let yaml = Yaml::text_to_string(text).map_err(|e| bad(&e))?;
            add(
                "texts".into(),
                yaml,
                &self.source.words_by,
                &self.word_checks,
            )?;
        }
        let music_by = &self.source.music_by;
        let yaml = Yaml::tune_to_string(&self.tune).map_err(|e| bad(&e))?;
        add("tunes".into(), yaml, music_by, &self.music_checks)?;
        let yaml = Yaml::arrangement_to_string(&self.arrangement).map_err(|e| bad(&e))?;
        let folder = PathBuf::from("arrangements").join(slug);
        add(folder, yaml, music_by, &self.music_checks)?;
        Ok(files)
    }

    fn has_accompaniment(setting: &ImportedSetting) -> bool {
        setting
            .notes
            .iter()
            .any(|note| note.issue == ImportIssue::AccompanimentLeftOut)
    }

    /// How many things there are to check.
    pub fn checks(&self) -> usize {
        self.music_checks.len() + self.word_checks.len()
    }

    /// `"22-23"`.
    fn pages(segment: &Segment) -> String {
        format!("{}-{}", segment.first, segment.last)
    }

    /// Notes that say the same become one sentence with all their measures.
    fn grouped(notes: &[ImportNote]) -> Vec<String> {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for note in notes {
            let what = ImportNote {
                measure: None,
                ..*note
            }
            .to_string();
            let measure = note.measure.map(|m| m.to_string());
            match groups.iter_mut().find(|(w, _)| *w == what) {
                Some((_, measures)) => measures.extend(measure),
                None => groups.push((what, measure.into_iter().collect())),
            }
        }
        groups
            .into_iter()
            .map(|(what, measures)| match measures.as_slice() {
                [] => what,
                [one] => format!("measure {one}: {what}"),
                many => format!("measures {}: {what}", many.join(", ")),
            })
            .collect()
    }

    fn word_checks(verses: &Verses, lyrics: &Lyrics) -> Vec<String> {
        let mut checks = vec![if verses.under_notes.is_empty() {
            "verse 1 was not readable; write it in".to_owned()
        } else {
            "verse 1 was read from under the notes and cut into lines by the program; correct it"
                .into()
        }];
        if !lyrics.lost.is_empty() {
            let lost: Vec<String> = lyrics.lost.iter().map(usize::to_string).collect();
            checks.push(format!(
                "verse 1: line {} was not found; write it where {} stands",
                lost.join(", "),
                Lyrics::LOST
            ));
        }
        if verses.stanzas.is_empty() {
            checks.push("no other verses were found".into());
            return checks;
        }
        checks.push("the program marked the syllables by rule; correct the wrong ones".into());
        let lengths: Vec<usize> = verses.stanzas.iter().map(Vec::len).collect();
        if lengths.iter().any(|n| *n != lengths[0]) {
            let lengths: Vec<String> = lengths.iter().map(usize::to_string).collect();
            checks.push(format!(
                "the other verses are not equally long: {} lines",
                lengths.join(", ")
            ));
        }
        checks
    }

    /// The time signature that fits most measures.
    fn likely_time(systems: &[PrintedSystem]) -> TimeSig {
        let mut lengths: Vec<Dur> = systems.iter().flat_map(|s| s.measures.clone()).collect();
        lengths.sort_unstable();
        let common = lengths
            .chunk_by(|a, b| a == b)
            .max_by_key(|same| same.len())
            .map(|same| same[0]);
        common
            .filter(|bar| bar.num() > 0 && bar.den().is_power_of_two())
            .and_then(|bar| {
                // A whole note is 4/4, a half note 2/4.
                let (beats, unit) = match (bar.num(), bar.den()) {
                    (1, den) if den < 4 => (4 / den, 4),
                    other => other,
                };
                Some(TimeSig {
                    beats: u8::try_from(beats).ok()?,
                    unit: u8::try_from(unit).ok()?,
                })
            })
            .unwrap_or(TimeSig { beats: 4, unit: 4 })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use hymn_kernel::import::MusicXml;

    /// A hymn of two 3/4 bars on one page, and its book.
    pub(crate) struct Fixture;

    impl Fixture {
        pub(crate) const XML: &'static str = "<score-partwise><part id=\"P1\">\
             <measure number=\"1\"><attributes><divisions>1</divisions>\
             <key><fifths>1</fifths></key></attributes>\
             <note><pitch><step>G</step><octave>4</octave></pitch><duration>3</duration></note>\
             </measure><measure number=\"2\">\
             <note><pitch><step>A</step><octave>4</octave></pitch><duration>3</duration></note>\
             </measure></part></score-partwise>";

        pub(crate) fn segment() -> Segment {
            Segment {
                number: 8,
                title: "Good Christian men, rejoice.".into(),
                first: 22,
                last: 23,
            }
        }

        pub(crate) fn draft(pages: &[&str]) -> Draft {
            let manifest = HymnalManifest::from_yaml(&format!(
                "{{slug: test-book, title: A Book, year: 1871, publisher: P, pd-basis: pre-1931, \
                 scan: {{origin: o, file: scan.pdf, pages: 50, sha256: {}}}}}",
                "a".repeat(64)
            ))
            .unwrap();
            let source = Source {
                hymnal: "test-book".into(),
                scan_sha256: "a".repeat(64),
                words_by: "tesseract 5.5.6".into(),
                music_by: "Audiveris 5.11.0".into(),
            };
            let setting = MusicXml::setting_from_str(Self::XML).unwrap();
            let verses = Verses::read(pages);
            Draft::new(&manifest, &source, &Self::segment(), setting, verses).unwrap()
        }

        /// A page as homr reads it: a singer above a piano.
        pub(crate) fn xml_with_piano() -> String {
            let note = |staff| {
                format!(
                    "<note><pitch><step>G</step><octave>4</octave></pitch>\
                     <duration>3</duration><staff>{staff}</staff></note>"
                )
            };
            let part = |body: &str| format!("<part id=\"P\"><measure>{body}</measure></part>");
            let back = "<backup><duration>3</duration></backup>";
            format!(
                "<score-partwise>{}{}</score-partwise>",
                part(&note(1)),
                part(&(note(1) + back + &note(2)))
            )
        }
    }

    const PAGES: [&str; 2] = [
        "8 Good Christian men\n1. Good Chris-tian men, re -joice . . With heart, and soul, and voice; Joy! Joy!\n",
        "2.\nGood Christian men, rejoice\nWith heart, and soul, and voice;\nJoy! Joy!\n",
    ];

    #[test]
    fn files_are_valid_corpus_files_that_name_their_source() {
        let files = Fixture::draft(&PAGES).files().unwrap();
        let paths: Vec<_> = files.iter().map(|(p, _)| p.to_str().unwrap()).collect();
        assert_eq!(
            paths,
            [
                "texts/test-book-008.yaml",
                "tunes/test-book-008.yaml",
                "arrangements/test-book-008/test-book-008.yaml"
            ]
        );
        let text = Yaml::text_from_str(&files[0].1).unwrap();
        assert_eq!(text.incipit, "Good Christian men, rejoice");
        assert_eq!(text.stanzas.len(), 2);
        assert_eq!(
            text.stanzas[0].lines[0].text(),
            "Good Christian men, rejoice"
        );
        assert_eq!(text.stanzas[0].lines[1].syllable_count(), 6);
        assert_eq!(text.stanzas[1].lines[0].syllable_count(), 6);
        assert_eq!(text.stanzas[1].lines[2].text(), "Joy! Joy!");
        let tune = Yaml::tune_from_str(&files[1].1).unwrap();
        assert_eq!(tune.name.as_str(), "GOOD CHRISTIAN MEN, REJOICE");
        assert_eq!(
            tune.origin[0].page.as_deref(),
            Some("No. 8, scan pages 22-23")
        );
        Yaml::arrangement_from_str(&files[2].1).unwrap();
        for (path, yaml) in &files {
            for part in [
                "\nx-draft:\n  hymnal: test-book\n  number: 8\n  scan-sha256: aaaa",
                "\n  scan-pages: 22-23\n  read-by: ",
                "\n  check:\n  - ",
                "public-domain: pre-1931\n",
            ] {
                assert!(yaml.contains(part), "{}: {yaml}", path.display());
            }
        }
        assert!(files[0].1.contains("read-by: tesseract 5.5.6\n"));
        assert!(files[2].1.contains("read-by: Audiveris 5.11.0\n"));
    }

    #[test]
    fn a_hymn_with_a_piano_is_alpha() {
        let plain = Fixture::draft(&PAGES);
        assert!(!plain.is_alpha);
        assert!(!plain.files().unwrap()[1].1.contains("status:"));
        let xml = Fixture::xml_with_piano();
        let setting = MusicXml::setting_from_pages(&[(1, &xml)]).unwrap();
        assert!(Draft::has_accompaniment(&setting));
        let alpha = Draft {
            is_alpha: true,
            ..plain
        };
        for (path, yaml) in alpha.files().unwrap() {
            let start = "\nx-draft:\n  status: alpha\n  hymnal: test-book\n";
            assert!(yaml.contains(start), "{}: {yaml}", path.display());
        }
    }

    #[test]
    fn what_was_not_read_is_assumed_and_listed() {
        let draft = Fixture::draft(&PAGES);
        assert_eq!(draft.arrangement.time, TimeSig { beats: 3, unit: 4 });
        assert_eq!(draft.arrangement.voices.len(), 1);
        assert!(
            draft.music_checks[0].starts_with("time signature not read; 3/4"),
            "{:?}",
            draft.music_checks
        );
        assert!(
            draft
                .music_checks
                .contains(&"measure 1: major assumed; the key may be minor".to_owned())
        );
        assert_eq!(draft.checks(), draft.music_checks.len() + 2);
    }

    #[test]
    fn a_hymn_without_words_has_no_text_file() {
        let draft = Fixture::draft(&["", "~~ —| ="]);
        assert_eq!(draft.text, None);
        assert_eq!(draft.files().unwrap().len(), 2);
        assert_eq!(draft.word_checks.len(), 2);
    }

    #[test]
    fn likely_time_is_the_most_common_bar() {
        for (bars, expected) in [
            (&[(1, 4), (1, 1), (1, 1)][..], (4, 4)),
            (&[(1, 2), (1, 2), (3, 8)][..], (2, 4)),
            (&[(3, 2)][..], (3, 2)),
            (&[(9, 8), (9, 8), (1, 1)][..], (9, 8)),
            (&[(1, 3)][..], (4, 4)),
            (&[][..], (4, 4)),
        ] {
            let system = PrintedSystem {
                page: 1,
                measures: bars.iter().map(|&(n, d)| Dur::new(n, d).unwrap()).collect(),
            };
            let time = Draft::likely_time(&[system]);
            assert_eq!((time.beats, time.unit), expected, "{bars:?}");
        }
    }

    #[test]
    fn name_from_takes_names_people_and_page_from_the_index() {
        let mut draft = Fixture::draft(&PAGES);
        let checks = draft.checks();
        let entry = IndexEntry {
            number: 8,
            first_line: "Good Christian men, rejoice".into(),
            title: Some("A Carol".into()),
            words: "The Rev. Dr. Neale".into(),
            air: "Old German. Har. by J. S.".into(),
            page: Some(16),
        };
        draft.name_from(&entry);
        let files = draft.files().unwrap();
        let text = Yaml::text_from_str(&files[0].1).unwrap();
        assert_eq!(text.incipit, "Good Christian men, rejoice");
        assert_eq!(text.title.as_deref(), Some("A Carol"));
        assert_eq!(text.attribution.authors().next().unwrap().name, "Neale");
        assert_eq!(text.origin[0].page.as_deref(), Some("No. VIII, p. 16"));
        let tune = Yaml::tune_from_str(&files[1].1).unwrap();
        assert_eq!(tune.name.as_str(), "A CAROL");
        assert_eq!(tune.composer[0].name, "Old German");
        assert_eq!(tune.origin, text.origin);
        let setting = Yaml::arrangement_from_str(&files[2].1).unwrap();
        assert_eq!(setting.arranger[0].name, "J. S.");
        // The note as printed stays in view until a person has settled the names.
        assert_eq!(draft.checks(), checks + 2);
        assert!(files[0].1.contains("The Rev. Dr. Neale"));

        // Without a page the pages of the scan stay.
        let mut draft = Fixture::draft(&PAGES);
        draft.name_from(&IndexEntry {
            page: None,
            ..entry
        });
        let page = draft.tune.origin[0].page.as_deref();
        assert_eq!(page, Some("No. 8, scan pages 22-23"));
    }

    #[test]
    fn equal_notes_are_grouped() {
        use hymn_kernel::import::ImportIssue;
        let note = |measure, issue| ImportNote { measure, issue };
        let unison = ImportIssue::UnisonAssumed { staff: 1 };
        assert_eq!(
            Draft::grouped(&[
                note(None, ImportIssue::LyricsIgnored),
                note(Some(2), unison),
                note(Some(3), ImportIssue::RepeatIgnored),
                note(Some(5), unison),
            ]),
            [
                "words under the notes not read",
                "measures 2, 5: one note on staff 1 given to both lines",
                "measure 3: repeat or ending left out",
            ]
        );
    }
}
