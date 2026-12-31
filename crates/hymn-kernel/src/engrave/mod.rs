//! # `engrave` — pure LilyPond source generation (EPIC-05)
//!
//! The most instructive purity cut in the repo: [`Lily::engrave`] turns a valid
//! [`Hymn`] into LilyPond **source text** and nothing else. It writes no file,
//! spawns no `lilypond`, knows no paths — compiling the source into PDF/SVG/MIDI
//! is EPIC-06's adapter. This function needs no dependency, so the module is not
//! feature-gated and the default graph stays empty.
//!
//! Transposition is applied *in the kernel* (via [`Arrangement::transpose`](crate::tune::Arrangement::transpose)),
//! not by emitting `\transpose`: the emitted notes are already in the target
//! key, so the source is WYSIWYG and the goldens are diffable.

use core::fmt;

use crate::hymn::Hymn;
use crate::tune::pitch::{Interval, TransposeError};

mod beams;
mod book;
mod escape;
mod header;
mod layout;
mod lyrics;
mod pitchname;
mod proof;
mod score;
mod width;

pub use book::BookOptions;

/// Namespace for the LilyPond engraver: every hymn / hymnal → LilyPond source
/// function, and the small serializers they share (pitches, durations, keys,
/// escaping, headers, lyrics, score blocks).
///
/// Zero-sized. LilyPond is an output *format*, so these are associated
/// functions on a namespace, never `Display` impls on the domain types.
///
/// Only [`Lily::engrave`], [`Lily::book`] and [`Lily::proof`] are public. The serializers they
/// share are crate-internal, so they are not frozen as API:
///
/// ```compile_fail
/// let _ = hymn_kernel::engrave::Lily::quoted("x");
/// ```
pub struct Lily;

/// A complete LilyPond source document. A newtype so the pure text output has a
/// name and cannot be confused with an arbitrary `String`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LilySource(String);

impl LilySource {
    /// Wrap an existing LilyPond source string — for a caller that has source
    /// from elsewhere (a hand-edited file, another emitter) and wants to hand it
    /// to a renderer. [`Lily::engrave`] is the usual way to obtain one.
    pub fn from_raw(source: impl Into<String>) -> LilySource {
        LilySource(source.into())
    }

    /// The source as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// Consume into the owned `String`.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for LilySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Paper size for the emitted `\paper` setup.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Paper {
    /// ISO A4.
    #[default]
    A4,
    /// US Letter.
    Letter,
}

impl Paper {
    fn ly_name(self) -> &'static str {
        match self {
            Paper::A4 => "a4",
            Paper::Letter => "letter",
        }
    }
}

/// Which stanzas to engrave.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum StanzaSelection {
    /// Every stanza, in order.
    #[default]
    All,
    /// Only these stanza indices (out-of-range indices are ignored), in order.
    Only(Vec<usize>),
}

/// Where the verses print.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LyricPlacement {
    /// Up to five verses under the notes and the others as numbered text after
    /// the music. Only the first is under the notes when that is what it takes
    /// to put the hymn, or at least its music, on one page.
    #[default]
    OnePage,
    /// Between the upper and lower staff (the classic hymn plate).
    Interlinear,
    /// The first verse between the staves, the others as numbered text after
    /// the music.
    VersesAfter,
    /// Below the whole system.
    BlockBelow,
}

/// Whether to print the tune-name/meter caption.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CaptionStyle {
    /// `TUNE NAME  meter` in the header (the hymnal-corner convention).
    #[default]
    TuneAndMeter,
    /// No caption.
    None,
}

/// Options governing an [`Lily::engrave`] run. `Default` is the classic hymn plate:
/// A4, all stanzas on one page, no MIDI, tune-and-meter caption.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EngraveOptions {
    /// The pinned LilyPond `\version` string (EPIC-06 verifies against the
    /// real binary).
    pub version: &'static str,
    /// Paper size.
    pub paper: Paper,
    /// Staff height in points; words and titles scale with it. LilyPond's own
    /// default is 20, too large for a hymn page. With
    /// [`LyricPlacement::OnePage`], [`Lily::engrave`] takes up to two points less
    /// when that puts the hymn on one page.
    pub staff_size: u8,
    /// Optional spelled transposition, applied to the arrangement before
    /// emission (delegates to [`Arrangement::transpose`](crate::tune::Arrangement::transpose)).
    pub transpose: Option<Interval>,
    /// Which stanzas to print.
    pub stanzas: StanzaSelection,
    /// Where the verses print.
    pub lyrics: LyricPlacement,
    /// Emit a `\midi` block.
    pub midi: bool,
    /// Quarter-note tempo for the `\midi` block.
    pub midi_tempo: u16,
    /// Tune-name/meter caption style.
    pub caption: CaptionStyle,
}

impl Default for EngraveOptions {
    fn default() -> Self {
        EngraveOptions {
            version: "2.24.0",
            paper: Paper::A4,
            staff_size: Self::STAFF_SIZE,
            transpose: None,
            stanzas: StanzaSelection::All,
            lyrics: LyricPlacement::OnePage,
            midi: false,
            midi_tempo: 90,
            caption: CaptionStyle::TuneAndMeter,
        }
    }
}

impl EngraveOptions {
    /// The default staff height in points.
    pub(crate) const STAFF_SIZE: u8 = 16;
}

impl Lily {
    /// The lines every document opens with: version, paper and staff size.
    fn preamble(version: &str, paper: Paper, staff_size: u8) -> String {
        format!(
            "\\version \"{version}\"\n\
             #(set-default-paper-size \"{}\")\n\
             #(set-global-staff-size {staff_size})\n\n",
            paper.ly_name()
        )
    }

    /// Engrave a hymn as complete, compilable LilyPond source. Pure and
    /// deterministic: identical inputs yield byte-identical output.
    ///
    /// # Errors
    ///
    /// A [`TransposeError`] when [`EngraveOptions::transpose`] moves the key or
    /// a note to a spelling with more than two sharps or flats. Without a
    /// transposition this never fails.
    pub fn engrave(hymn: &Hymn, opts: &EngraveOptions) -> Result<LilySource, TransposeError> {
        // Transpose in the kernel so the emitted notes are already in the key.
        let arrangement = match opts.transpose {
            Some(by) => hymn.arrangement().transpose(by)?,
            None => hymn.arrangement().clone(),
        };

        let opts = &EngraveOptions {
            staff_size: Self::staff_size(hymn, opts),
            ..opts.clone()
        };
        let mut out = Self::preamble(opts.version, opts.paper, opts.staff_size);
        out.push_str(&Self::header(hymn, opts));
        out.push('\n');

        out.push_str(&Self::global_definition(&arrangement, ""));
        out.push_str(&Self::voice_definitions(
            &arrangement,
            Self::chorus_start(hymn),
            "",
        ));

        let verses = Self::verses(hymn, opts);
        let (lyric_defs, lyric_vars) = Self::lyric_definitions(hymn, &verses, "");
        out.push_str(&lyric_defs);

        let midi = opts.midi.then_some(opts.midi_tempo);
        out.push_str(&Self::score_block(
            &arrangement,
            &lyric_vars,
            "",
            verses.placement,
            Self::word_gap(hymn, opts, &verses),
            midi,
        ));
        out.push_str(&Self::verses_after(hymn, &verses));

        Ok(LilySource(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hymn::PairingPolicy;
    use crate::text::HymnText;
    use crate::tune::Arrangement;
    use crate::tune::Tune;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn amazing_grace_hymn() -> Hymn {
            Hymn::pair(
                crate::hymn::HymnId::new("amazing-grace-azmon").unwrap(),
                HymnText::amazing_grace(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn while_shepherds_unison() -> Hymn {
            Hymn::pair(
                crate::hymn::HymnId::new("while-shepherds-winchester").unwrap(),
                HymnText::while_shepherds_watched(),
                Tune::winchester_old(),
                Arrangement::winchester_old_unison(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn hostile_hymn() -> Hymn {
            // Amazing Grace with markup-hostile strings in title, author, and a
            // lyric syllable — must survive escaping and still align to AZMON.
            let mut text = HymnText::amazing_grace();
            text.title = Some(r#"Grace: "so" \sweet\ #1"#.to_owned());
            text.incipit = text.title.clone().unwrap();
            text.attribution.credits[0].name = r#"O'Brien & "Co." \x"#.to_owned();
            // Replace one syllable with a comma-bearing token.
            text.stanzas[0].lines[0].syllables[3].text = "sound,".to_owned();
            Hymn::pair(
                crate::hymn::HymnId::new("hostile").unwrap(),
                text,
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        fn alleluia_melisma() -> Hymn {
            // A one-line "Al-le-lu-ia" whose final syllable is a two-note melisma,
            // to exercise slur emission and the `__` lyric extender.
            use crate::text::{Line, Stanza, Syllable};
            use crate::tune::duration::{Dur, Key, Mode, TimeSig};
            use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
            use crate::tune::pitch::{Pitch, PitchClass, Step};
            use crate::tune::{Arrangement, ArrangementId, Tune, TuneId, TuneName, Voice, Voicing};

            let note = |step, slur| Event::Note {
                pitch: Pitch {
                    step,
                    alter: 0,
                    octave: 4,
                },
                dur: Dur::quarter(),
                tie: false,
                slur,
                fermata: false,
            };
            // 5 notes, 4 syllable-bearing groups: the last is a Start+Continue melisma.
            let melody = Melody::new(vec![Phrase::new(vec![
                note(Step::C, SlurFlag::None),
                note(Step::D, SlurFlag::None),
                note(Step::E, SlurFlag::None),
                note(Step::G, SlurFlag::Start),
                note(Step::F, SlurFlag::Continue),
            ])]);

            let mut text = HymnText::amazing_grace();
            text.id = crate::text::TextId::new("alleluia").unwrap();
            text.title = Some("Alleluia".to_owned());
            text.incipit = "Alleluia".to_owned();
            text.meter = "4".parse().unwrap();
            text.refrain = None;
            text.stanzas = vec![Stanza {
                lines: vec![Line {
                    syllables: vec![
                        Syllable::word("Al"),
                        Syllable::cont("le"),
                        Syllable::cont("lu"),
                        Syllable::cont("ia"),
                    ],
                }],
            }];

            let tune = Tune {
                id: TuneId::new("alleluia-tune").unwrap(),
                name: TuneName::new("ALLELUIA"),
                melody: melody.clone(),
                composer: vec![],
                origin: vec![],
                rights: crate::common::Rights::PublicDomain {
                    basis: crate::common::PdBasis::PublishedBefore(1900),
                },
            };
            let arrangement = Arrangement {
                id: ArrangementId::new("alleluia-unison").unwrap(),
                tune: TuneId::new("alleluia-tune").unwrap(),
                key: Key {
                    tonic: PitchClass {
                        step: Step::C,
                        alter: 0,
                    },
                    mode: Mode::Major,
                },
                time: TimeSig { beats: 4, unit: 4 },
                pickup: None,
                voices: Voicing::new().with(Voice::Soprano, melody),
                double_bars: vec![],
                arranger: vec![],
                rights: crate::common::Rights::PublicDomain {
                    basis: crate::common::PdBasis::PublishedBefore(1900),
                },
            };
            Hymn::pair(
                crate::hymn::HymnId::new("alleluia").unwrap(),
                text,
                tune,
                arrangement,
                PairingPolicy::Strict,
            )
            .unwrap()
        }

        /// G major down a major third -> Eb major (spelling-correct).
        fn down_to_ef() -> Interval {
            Interval {
                generic: -2,
                chroma: -4,
            }
        }

        // Golden files live under tests/golden/*.ly (checked in, reviewed diff by
        // diff — the Gold Standard). They are unit tests, not tests/engrave_golden.rs,
        // because the `#[cfg(test)]` fixtures they build from are not visible to an
        // integration test; the .ly files still live in the tests/golden/ layout.
        fn assert_golden(golden: &str, src: LilySource) {
            // Normalize trailing newline (files keep a final newline).
            assert_eq!(src.as_str().trim_end(), golden.trim_end());
        }
    }

    #[test]
    fn golden_melisma() {
        Fixture::assert_golden(
            include_str!("../../tests/golden/alleluia_melisma.ly"),
            Lily::engrave(&Fixture::alleluia_melisma(), &EngraveOptions::default()).unwrap(),
        );
    }

    #[test]
    fn golden_azmon_satb() {
        Fixture::assert_golden(
            include_str!("../../tests/golden/azmon_satb.ly"),
            Lily::engrave(&Fixture::amazing_grace_hymn(), &EngraveOptions::default()).unwrap(),
        );
    }

    #[test]
    fn golden_winchester_unison() {
        Fixture::assert_golden(
            include_str!("../../tests/golden/winchester_unison.ly"),
            Lily::engrave(
                &Fixture::while_shepherds_unison(),
                &EngraveOptions::default(),
            )
            .unwrap(),
        );
    }

    #[test]
    fn golden_transposed_ef() {
        Fixture::assert_golden(
            include_str!("../../tests/golden/azmon_satb_transposed_ef.ly"),
            Lily::engrave(
                &Fixture::amazing_grace_hymn(),
                &EngraveOptions {
                    transpose: Some(Fixture::down_to_ef()),
                    ..Default::default()
                },
            )
            .unwrap(),
        );
    }

    #[test]
    fn golden_midi() {
        Fixture::assert_golden(
            include_str!("../../tests/golden/azmon_satb_midi.ly"),
            Lily::engrave(
                &Fixture::amazing_grace_hymn(),
                &EngraveOptions {
                    midi: true,
                    ..Default::default()
                },
            )
            .unwrap(),
        );
    }

    #[test]
    fn golden_hostile_chars() {
        Fixture::assert_golden(
            include_str!("../../tests/golden/hostile_chars.ly"),
            Lily::engrave(&Fixture::hostile_hymn(), &EngraveOptions::default()).unwrap(),
        );
    }

    #[test]
    fn engrave_is_deterministic() {
        let hymn = Fixture::amazing_grace_hymn();
        let opts = EngraveOptions::default();
        assert_eq!(
            Lily::engrave(&hymn, &opts).unwrap(),
            Lily::engrave(&hymn, &opts).unwrap()
        );
    }

    #[test]
    fn source_has_the_expected_skeleton() {
        let src = Lily::engrave(&Fixture::amazing_grace_hymn(), &EngraveOptions::default())
            .unwrap()
            .into_string();
        assert!(src.starts_with("\\version \"2.24.0\"\n"));
        assert!(src.contains("\\header {"));
        assert!(src.contains("title = \"Amazing Grace\""));
        assert!(src.contains("\\new ChoirStaff <<"));
        assert!(src.contains("\\clef bass"));
        assert!(src.contains("\\lyricmode {"));
        assert!(src.contains("A -- maz -- ing grace"));
        assert!(src.trim_end().ends_with('}'));
    }

    #[test]
    fn transpose_option_changes_the_key_and_notes() {
        let hymn = Fixture::amazing_grace_hymn();
        let plain = Lily::engrave(&hymn, &EngraveOptions::default())
            .unwrap()
            .into_string();
        let up_major_second = Interval {
            generic: 1,
            chroma: 2,
        };
        let moved = Lily::engrave(
            &hymn,
            &EngraveOptions {
                transpose: Some(up_major_second),
                ..Default::default()
            },
        )
        .unwrap()
        .into_string();
        // G major -> A major.
        assert!(plain.contains("\\key g \\major"));
        assert!(moved.contains("\\key a \\major"));
        assert_ne!(plain, moved);
    }

    #[test]
    fn engrave_lily_engrave_refuses_a_transposition_it_cannot_spell() {
        // G major up three semitones on the same letter would need G♯♯♯.
        let out = Lily::engrave(
            &Fixture::amazing_grace_hymn(),
            &EngraveOptions {
                transpose: Some(Interval {
                    generic: 0,
                    chroma: 3,
                }),
                ..Default::default()
            },
        );
        assert!(matches!(out, Err(TransposeError::AlterOutOfRange { .. })));
    }

    #[test]
    fn midi_option_emits_a_midi_block() {
        let hymn = Fixture::amazing_grace_hymn();
        let without = Lily::engrave(&hymn, &EngraveOptions::default())
            .unwrap()
            .into_string();
        let with = Lily::engrave(
            &hymn,
            &EngraveOptions {
                midi: true,
                midi_tempo: 100,
                ..Default::default()
            },
        )
        .unwrap()
        .into_string();
        assert!(!without.contains("\\midi"));
        assert!(with.contains("\\midi { \\tempo 4 = 100 }"));
    }

    #[test]
    fn block_below_places_lyrics_after_the_lower_staff() {
        let src = Lily::engrave(
            &Fixture::amazing_grace_hymn(),
            &EngraveOptions {
                lyrics: LyricPlacement::BlockBelow,
                ..Default::default()
            },
        )
        .unwrap()
        .into_string();
        let lyric_at = src.find("\\lyricsto").unwrap();
        let bass_staff_at = src.rfind("\\clef bass").unwrap();
        assert!(
            lyric_at > bass_staff_at,
            "BlockBelow lyrics must follow the lower staff"
        );
    }

    #[test]
    fn engrave_lily_engrave_sings_the_refrain_after_the_first_verse_only() {
        // Two CM stanzas + a refrain whose words are unique, on a tune that
        // carries it (8.6.8.6.8.6).
        use crate::text::{Line, Refrain, Syllable};
        let mut text = HymnText::amazing_grace();
        text.stanzas.push(text.stanzas[0].clone());
        let word = |w: &str| Syllable::word(w);
        text.refrain = Some(Refrain {
            lines: vec![
                Line {
                    syllables: ["Glo", "ry", "glo", "ry", "to", "the", "new", "born"]
                        .map(word)
                        .to_vec(),
                },
                Line {
                    syllables: ["King", "of", "all", "the", "earth", "Amen"]
                        .map(word)
                        .to_vec(),
                },
            ],
        });
        let mut tune = Tune::azmon();
        let extra = tune.melody.phrases[..2].to_vec();
        tune.melody.phrases.extend(extra);
        let mut arrangement = Arrangement::azmon_satb();
        for (voice, melody) in Arrangement::azmon_satb().voices.iter() {
            let mut melody = melody.clone();
            melody.phrases.extend_from_within(..2);
            arrangement.voices = arrangement.voices.with(voice, melody);
        }
        let hymn = Hymn::pair(
            crate::hymn::HymnId::new("refrain").unwrap(),
            text,
            tune,
            arrangement,
            PairingPolicy::Strict,
        )
        .unwrap();

        let src = Lily::engrave(&hymn, &EngraveOptions::default()).unwrap();

        let verse = |name: &str| {
            src.as_str()
                .lines()
                .find(|l| l.starts_with(&format!("{name} = ")))
                .unwrap()
                .to_owned()
        };
        assert!(
            verse("verseA")
                .ends_with("I see Glo ry glo ry to the new born King of all the earth Amen }"),
            "{src}"
        );
        assert!(!verse("verseB").contains("Glo"), "{src}");

        // A thin double bar and a label open the chorus, once in the score.
        let score = src.as_str();
        assert_eq!(score.matches("\\bar \"||\"").count(), 1, "{src}");
        assert_eq!(score.matches("\\sectionLabel").count(), 1, "{src}");
        let soprano: Vec<&str> = score
            .split("soprano = {\n")
            .nth(1)
            .unwrap()
            .lines()
            .collect();
        assert!(soprano[3].ends_with(" \\bar \"||\" \\break"), "{src}");
        assert!(
            soprano[4].starts_with("    \\sectionLabel \"Chorus\" "),
            "{src}"
        );

        // After the music, a cue stands for the chorus.
        let src = Lily::engrave(
            &hymn,
            &EngraveOptions {
                lyrics: LyricPlacement::VersesAfter,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            src.as_str().matches("\\italic \"Chorus\"").count(),
            1,
            "{src}"
        );
    }

    #[test]
    fn engrave_lily_engrave_prints_later_verses_after_the_music_when_they_overflow() {
        // Forty verses do not fit on one page, but the music does.
        let mut text = HymnText::amazing_grace();
        text.stanzas = vec![text.stanzas[0].clone(); 2];
        text.stanzas[1].lines[0].syllables[0].text = "Se\"cond".to_owned();
        let pair = |text: HymnText| {
            Hymn::pair(
                crate::hymn::HymnId::new("long").unwrap(),
                text,
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        };
        let engrave = |hymn: &Hymn, lyrics| {
            Lily::engrave(
                hymn,
                &EngraveOptions {
                    lyrics,
                    ..Default::default()
                },
            )
            .unwrap()
            .into_string()
        };
        let short = pair(text.clone());
        text.stanzas = [&text.stanzas[..], &vec![text.stanzas[0].clone(); 38][..]].concat();
        let long = pair(text);

        let src = engrave(&long, LyricPlacement::OnePage);
        assert_eq!(src.matches("\\lyricsto").count(), 5, "{src}");
        assert!(src.contains("verseA = \\lyricmode { \\set stanza = \"1.\" A --"));
        let src = engrave(&long, LyricPlacement::VersesAfter);
        assert_eq!(src.matches("\\lyricsto").count(), 1, "{src}");
        let (_, after) = src
            .split_once("\n}\n\n\\markup")
            .expect("text after the score");
        assert_eq!(after.matches("\\line { \\bold ").count(), 39, "{after}");
        assert_eq!(
            after.matches("\n  \\pad-x #2 \\column {").count(),
            2,
            "{after}"
        );
        assert!(after.contains(
            "\\line { \\bold \"2.\" \\column {\n      \"Se\\\"condmazing grace how sweet the sound\"\n"
        ), "{after}");
        assert!(!after.contains("Chorus"), "{after}");
        // One empty line after every verse.
        assert_eq!(
            after.matches("    } }\n    \\vspace #1.5\n").count(),
            39,
            "{after}"
        );

        // Two verses fit, and a caller's own choice wins over the page.
        assert!(!engrave(&short, LyricPlacement::OnePage).contains("\\markup"));
        assert!(engrave(&short, LyricPlacement::VersesAfter).contains("\\bold \"2.\""));
        assert!(!engrave(&long, LyricPlacement::Interlinear).contains("\\markup"));
    }

    #[test]
    fn engrave_lily_engrave_prints_a_little_smaller_when_that_saves_a_page() {
        let size = |verses: usize, lyrics, staff_size| {
            let mut text = HymnText::amazing_grace();
            text.stanzas = vec![text.stanzas[0].clone(); verses];
            let hymn = Hymn::pair(
                crate::hymn::HymnId::new("verses").unwrap(),
                text,
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            );
            let opts = EngraveOptions {
                lyrics,
                staff_size,
                ..Default::default()
            };
            let src = Lily::engrave(&hymn.unwrap(), &opts).unwrap().into_string();
            let (_, size) = src.split_once("#(set-global-staff-size ").unwrap();
            size.split_once(')').unwrap().0.parse::<u8>().unwrap()
        };
        assert_eq!(size(17, LyricPlacement::OnePage, 16), 16);
        // It just misses the page: as little smaller as it needs.
        assert_eq!(size(19, LyricPlacement::OnePage, 16), 15);
        assert_eq!(size(21, LyricPlacement::OnePage, 16), 14);
        // It needs two pages anyway, so they stay easy to read.
        assert_eq!(size(23, LyricPlacement::OnePage, 16), 16);
        // The size is the caller's, and so is a placement that names one.
        assert_eq!(size(19, LyricPlacement::OnePage, 15), 15);
        assert_eq!(size(19, LyricPlacement::VersesAfter, 16), 16);
        assert_eq!(size(200, LyricPlacement::OnePage, 1), 1);
    }

    #[test]
    fn engrave_lily_engrave_prints_at_most_five_verses_under_the_notes() {
        let engrave = |verses: usize, lyrics| {
            let mut text = HymnText::amazing_grace();
            text.stanzas = vec![text.stanzas[0].clone(); verses];
            let hymn = Hymn::pair(
                crate::hymn::HymnId::new("verses").unwrap(),
                text,
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            );
            let opts = EngraveOptions {
                lyrics,
                ..Default::default()
            };
            let src = Lily::engrave(&hymn.unwrap(), &opts).unwrap().into_string();
            (
                src.matches("\\lyricsto").count(),
                src.matches("\\line { \\bold ").count(),
                src.matches("\\set stanza").count(),
            )
        };
        // Under the notes, after the music, numbers under the notes.
        assert_eq!(engrave(5, LyricPlacement::OnePage), (5, 0, 0));
        assert_eq!(engrave(6, LyricPlacement::OnePage), (5, 1, 5));
        assert_eq!(engrave(15, LyricPlacement::OnePage), (5, 10, 5));
        // The caller's own choice has no such limit.
        assert_eq!(engrave(6, LyricPlacement::Interlinear), (6, 0, 0));
        assert_eq!(engrave(6, LyricPlacement::VersesAfter), (1, 5, 1));
    }

    #[test]
    fn engrave_lily_engrave_prints_every_second_of_five_verses_bold() {
        let bold = |verses: usize| -> Vec<bool> {
            let mut text = HymnText::amazing_grace();
            text.stanzas = vec![text.stanzas[0].clone(); verses];
            let hymn = Hymn::pair(
                crate::hymn::HymnId::new("verses").unwrap(),
                text,
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            );
            let src = Lily::engrave(&hymn.unwrap(), &EngraveOptions::default()).unwrap();
            src.as_str()
                .lines()
                .filter(|line| line.contains("\\lyricmode"))
                .map(|line| line.contains("LyricText.font-series = #'bold"))
                .collect()
        };
        assert_eq!(bold(5), [false, true, false, true, false]);
        // The other verses are text after the music; these five are as above.
        assert_eq!(bold(6), [false, true, false, true, false]);
        // Four are easy to tell apart.
        assert_eq!(bold(4), [false; 4]);
    }

    #[test]
    fn stanza_selection_limits_verses() {
        // Amazing Grace fixture has one stanza; selecting only stanza 5 yields
        // no verse blocks but still a valid score.
        let hymn = Fixture::amazing_grace_hymn();
        let src = Lily::engrave(
            &hymn,
            &EngraveOptions {
                stanzas: StanzaSelection::Only(vec![5]),
                ..Default::default()
            },
        )
        .unwrap()
        .into_string();
        assert!(!src.contains("\\lyricmode"));
        // No chorus: no double bar, no label.
        assert!(!src.contains("\\bar \"||\"") && !src.contains("\\sectionLabel"));
        assert!(src.contains("\\new ChoirStaff <<"));
    }
}
