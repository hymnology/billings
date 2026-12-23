//! The `\score { }` block: voice music definitions and the two-staff
//! ChoirStaff (S+A upper with split stems, T+B lower) — the classic hymn plate.
//! A setting with fewer voices degrades gracefully (a lone soprano is one staff,
//! one voice, no stem splitting).

use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
use crate::tune::{Arrangement, Voice};

use super::Lily;
use super::LyricPlacement;

const VOICES: [(Voice, &str); 4] = [
    (Voice::Soprano, "soprano"),
    (Voice::Alto, "alto"),
    (Voice::Tenor, "tenor"),
    (Voice::Bass, "bass"),
];

impl Lily {
    /// Render one phrase's events, computing each slur's closing point from the
    /// following event (a `Continue` note closes the slur when the next event is
    /// not another `Continue`).
    fn render_phrase(phrase: &Phrase) -> String {
        let events = &phrase.events;
        let mut tokens = Vec::with_capacity(events.len());
        for (i, ev) in events.iter().enumerate() {
            let closes = matches!(
                ev,
                Event::Note {
                    slur: SlurFlag::Continue,
                    ..
                }
            ) && !matches!(
                events.get(i + 1),
                Some(Event::Note {
                    slur: SlurFlag::Continue,
                    ..
                })
            );
            tokens.push(Self::event(ev, closes));
        }
        tokens.join(" ")
    }

    /// Render a voice, one phrase per source line. With `phrase_breaks`, the
    /// printed line may end after each phrase (see
    /// [`Lily::global_definition`]).
    fn render_melody(m: &Melody, phrase_breaks: bool) -> String {
        let join = if phrase_breaks {
            " \\allowBreak\n    "
        } else {
            "\n    "
        };
        m.phrases
            .iter()
            .map(Self::render_phrase)
            .collect::<Vec<_>>()
            .join(join)
    }

    /// The `global = { … }` definition every staff opens with: key, time and,
    /// when the setting starts before beat one, the pickup as `\partial`.
    ///
    /// A setting with a pickup has phrases that end inside a bar. There a
    /// printed line may end only where a phrase ends, even mid-bar, so the next
    /// line opens with its own upbeat, as hymnals print it. LilyPond still
    /// picks how many phrases go on a line. A setting without a pickup breaks
    /// at bar lines, LilyPond's default.
    ///
    /// `suffix` namespaces the name as in [`Lily::voice_definitions`].
    pub(crate) fn global_definition(arr: &Arrangement, suffix: &str) -> String {
        let partial = arr.pickup.map_or_else(String::new, |p| {
            format!(
                "  \\partial {}\n\
                 \x20 \\set Score.forbidBreakBetweenBarLines = ##f\n\
                 \x20 \\override Score.NonMusicalPaperColumn.line-break-permission = ##f\n",
                Self::duration(&p)
            )
        });
        format!(
            "global{suffix} = {{\n  \\key {}\n  \\time {}/{}\n{partial}}}\n\n",
            Self::key(&arr.key),
            arr.time.beats,
            arr.time.unit
        )
    }

    /// The `soprano = { … }` … music variable definitions, one per present voice.
    /// Every voice ends with the final bar line (thin, then thick).
    /// `suffix` namespaces the variable names so a book can hold many entries
    /// (empty for a standalone hymn).
    pub(crate) fn voice_definitions(arr: &Arrangement, suffix: &str) -> String {
        let mut out = String::new();
        // Line breaks belong to the whole score, so one voice carries them.
        let mut phrase_breaks = arr.pickup.is_some();
        for (voice, name) in VOICES {
            if let Some(m) = arr.part(voice) {
                out.push_str(&format!(
                    "{name}{suffix} = {{\n    {}\n    \\bar \"|.\"\n}}\n\n",
                    Self::render_melody(m, phrase_breaks)
                ));
                phrase_breaks = false;
            }
        }
        out
    }

    /// The `\new Voice` lines for one staff that holds an upper and a lower
    /// voice: split stems when both are present, one plain voice when only one
    /// is, nothing when neither is.
    fn staff_voices(
        arr: &Arrangement,
        (upper, upper_name): (Voice, &str),
        (lower, lower_name): (Voice, &str),
        suffix: &str,
    ) -> String {
        match (arr.part(upper).is_some(), arr.part(lower).is_some()) {
            (true, true) => format!(
                "      \\new Voice = \"{upper_name}\" {{ \\voiceOne \\{upper_name}{suffix} }}\n\
                 \x20     \\new Voice = \"{lower_name}\" {{ \\voiceTwo \\{lower_name}{suffix} }}\n"
            ),
            (true, false) => {
                format!("      \\new Voice = \"{upper_name}\" {{ \\{upper_name}{suffix} }}\n")
            }
            (false, true) => {
                format!("      \\new Voice = \"{lower_name}\" {{ \\{lower_name}{suffix} }}\n")
            }
            (false, false) => String::new(),
        }
    }

    /// The `\score { }` block referencing the (suffixed) voice, `global`, and lyric
    /// variables. `midi` carries the tempo when a `\midi` block is wanted.
    ///
    /// Only staves with at least one present voice are drawn. Lyrics attach to
    /// the highest voice present (soprano in a full setting); with no voice at
    /// all, no lyric lines are emitted. Each lyric line sets
    /// `ignoreMelismata`, so the lyric tokens alone (one per note, from the
    /// alignment) place the syllables; slurs and ties do not.
    pub(crate) fn score_block(
        arr: &Arrangement,
        lyric_vars: &[String],
        suffix: &str,
        lyrics: LyricPlacement,
        midi: Option<u16>,
    ) -> String {
        let has = |v: Voice| arr.part(v).is_some();
        let target = VOICES.iter().find(|(v, _)| has(*v));
        let lyric_lines: String = match target {
            Some((_, name)) => lyric_vars
                .iter()
                .map(|v| {
                    format!(
                        "    \\new Lyrics \\with {{ ignoreMelismata = ##t }} \\lyricsto \"{name}\" \\{v}\n"
                    )
                })
                .collect(),
            None => String::new(),
        };
        let target_on_upper = matches!(target, Some((Voice::Soprano | Voice::Alto, _)));

        let mut s = String::from("\\score {\n  \\new ChoirStaff <<\n");
        // Two voices share each staff; equal rests at the same time print as
        // one centered rest, not one above the other.
        let staff = "    \\new Staff \\with { \\consists Merge_rests_engraver } <<\n";

        // Upper staff: soprano and alto, split stems when both are present.
        if has(Voice::Soprano) || has(Voice::Alto) {
            s.push_str(&format!("{staff}      \\global{suffix}\n"));
            s.push_str(&Self::staff_voices(
                arr,
                (Voice::Soprano, "soprano"),
                (Voice::Alto, "alto"),
                suffix,
            ));
            s.push_str("    >>\n");
        }

        if let LyricPlacement::Interlinear = lyrics
            && target_on_upper
        {
            s.push_str(&lyric_lines);
        }

        // Lower staff: tenor and bass, bass clef, split stems.
        if has(Voice::Tenor) || has(Voice::Bass) {
            s.push_str(&format!(
                "{staff}      \\global{suffix}\n      \\clef bass\n"
            ));
            s.push_str(&Self::staff_voices(
                arr,
                (Voice::Tenor, "tenor"),
                (Voice::Bass, "bass"),
                suffix,
            ));
            s.push_str("    >>\n");
        }

        // Interlinear lyrics for a setting with no upper voice sit under the
        // lower staff, the one that carries them.
        if let LyricPlacement::Interlinear = lyrics
            && !target_on_upper
        {
            s.push_str(&lyric_lines);
        }

        if let LyricPlacement::BlockBelow = lyrics {
            s.push_str(&lyric_lines);
        }

        // Phrase-by-phrase lines need the full width from the first one on.
        let layout = if arr.pickup.is_some() {
            "indent = 0 "
        } else {
            ""
        };
        s.push_str(&format!("  >>\n  \\layout {{ {layout}}}\n"));
        if let Some(tempo) = midi {
            s.push_str(&format!("  \\midi {{ \\tempo 4 = {tempo} }}\n"));
        }
        s.push_str("}\n");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::Voicing;
    use crate::tune::duration::Dur;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        /// The Azmon SATB setting cut down to the given voices.
        fn azmon_with(voices: &[Voice]) -> Arrangement {
            let mut arr = Arrangement::azmon_satb();
            let mut voicing = Voicing::new();
            for &v in voices {
                let m = arr.part(v).cloned().unwrap();
                voicing = voicing.with(v, m);
            }
            arr.voices = voicing;
            arr
        }

        fn score(arr: &Arrangement) -> String {
            Lily::score_block(
                arr,
                &["verseA".to_owned()],
                "",
                LyricPlacement::Interlinear,
                None,
            )
        }
    }

    #[test]
    fn engrave_score_lily_global_definition_prints_the_pickup_as_partial() {
        let arr = Arrangement {
            pickup: Some(Dur::quarter()),
            ..Arrangement::azmon_satb()
        };
        assert_eq!(
            Lily::global_definition(&arr, "a"),
            "globala = {\n  \\key g \\major\n  \\time 4/4\n  \\partial 4\n\
             \x20 \\set Score.forbidBreakBetweenBarLines = ##f\n\
             \x20 \\override Score.NonMusicalPaperColumn.line-break-permission = ##f\n}\n\n"
        );
    }

    #[test]
    fn engrave_score_lily_voice_definitions_with_pickup_allow_breaks_only_between_phrases() {
        let arr = Arrangement {
            pickup: Some(Dur::quarter()),
            ..Arrangement::azmon_satb()
        };
        let s = Lily::voice_definitions(&arr, "");
        // Four phrases have three joins. The first voice alone carries them.
        assert_eq!(s.matches(" \\allowBreak\n    ").count(), 3, "{s}");
        assert!(!s.contains("\\allowBreak\n    \\bar"), "{s}");
        let alto = s.split("alto = ").nth(1).unwrap();
        assert!(!alto.contains("\\allowBreak"), "{alto}");
    }

    #[test]
    fn engrave_score_lily_score_block_with_pickup_has_no_first_line_indent() {
        let arr = Arrangement {
            pickup: Some(Dur::quarter()),
            ..Arrangement::azmon_satb()
        };
        assert!(Fixture::score(&arr).contains("\n  \\layout { indent = 0 }\n"));
        let plain = Fixture::score(&Arrangement::azmon_satb());
        assert!(plain.contains("\n  \\layout { }\n"), "{plain}");
    }

    #[test]
    fn engrave_score_lily_voice_definitions_without_pickup_leave_breaks_to_lilypond() {
        let s = Lily::voice_definitions(&Arrangement::azmon_satb(), "");
        assert!(!s.contains("\\allowBreak"), "{s}");
    }

    #[test]
    fn engrave_score_lily_global_definition_without_pickup_has_no_partial() {
        assert_eq!(
            Lily::global_definition(&Arrangement::azmon_satb(), ""),
            "global = {\n  \\key g \\major\n  \\time 4/4\n}\n\n"
        );
    }

    #[test]
    fn engrave_score_lily_voice_definitions_end_every_voice_with_a_final_bar() {
        for voices in [
            &[Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass][..],
            &[Voice::Tenor][..],
        ] {
            let s = Lily::voice_definitions(&Fixture::azmon_with(voices), "");
            assert_eq!(
                s.matches("\n    \\bar \"|.\"\n}\n").count(),
                voices.len(),
                "{s}"
            );
        }
    }

    #[test]
    fn engrave_score_lily_score_block_merges_equal_rests_on_every_staff() {
        let s = Fixture::score(&Arrangement::azmon_satb());
        assert_eq!(s.matches("\\new Staff").count(), 2, "{s}");
        assert_eq!(
            s.matches("\\new Staff \\with { \\consists Merge_rests_engraver } <<")
                .count(),
            2,
            "{s}"
        );
    }

    #[test]
    fn engrave_score_lily_score_block_without_soprano_references_no_soprano() {
        let s = Fixture::score(&Fixture::azmon_with(&[Voice::Tenor, Voice::Bass]));
        assert!(!s.contains("soprano"), "{s}");
        // Lyrics attach to the highest present voice.
        assert!(s.contains("\\lyricsto \"tenor\""), "{s}");
        // Only the lower staff is drawn.
        assert_eq!(s.matches("\\new Staff").count(), 1, "{s}");
    }

    #[test]
    fn engrave_score_lily_score_block_lone_alto_is_one_unsplit_voice() {
        let s = Fixture::score(&Fixture::azmon_with(&[Voice::Alto]));
        assert!(!s.contains("soprano"), "{s}");
        assert!(s.contains("\\new Voice = \"alto\" { \\alto }"), "{s}");
        assert!(s.contains("\\lyricsto \"alto\""), "{s}");
    }

    #[test]
    fn engrave_score_lily_score_block_satb_still_targets_soprano() {
        let s = Fixture::score(&Arrangement::azmon_satb());
        assert!(s.contains("\\lyricsto \"soprano\""), "{s}");
        assert!(s.contains("\\voiceOne \\soprano"), "{s}");
        assert!(s.contains("\\voiceTwo \\alto"), "{s}");
    }
}
