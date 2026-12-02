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

    fn render_melody(m: &Melody) -> String {
        m.phrases
            .iter()
            .map(Self::render_phrase)
            .collect::<Vec<_>>()
            .join("\n    ")
    }

    /// The `soprano = { … }` … music variable definitions, one per present voice.
    /// `suffix` namespaces the variable names so a book can hold many entries
    /// (empty for a standalone hymn).
    pub(crate) fn voice_definitions(arr: &Arrangement, suffix: &str) -> String {
        let mut out = String::new();
        for (voice, name) in VOICES {
            if let Some(m) = arr.part(voice) {
                out.push_str(&format!(
                    "{name}{suffix} = {{\n    {}\n}}\n\n",
                    Self::render_melody(m)
                ));
            }
        }
        out
    }

    /// The `\score { }` block referencing the (suffixed) voice, `global`, and lyric
    /// variables. `midi` carries the tempo when a `\midi` block is wanted.
    pub(crate) fn score_block(
        arr: &Arrangement,
        lyric_vars: &[String],
        suffix: &str,
        lyrics: LyricPlacement,
        midi: Option<u16>,
    ) -> String {
        let has = |v: Voice| arr.part(v).is_some();

        let lyric_lines: String = lyric_vars
            .iter()
            .map(|v| format!("    \\new Lyrics \\lyricsto \"soprano\" \\{v}\n"))
            .collect();

        let mut s = String::from("\\score {\n  \\new ChoirStaff <<\n");

        // Upper staff: soprano, and alto beneath it with split stems if present.
        s.push_str(&format!("    \\new Staff <<\n      \\global{suffix}\n"));
        if has(Voice::Alto) {
            s.push_str(&format!(
                "      \\new Voice = \"soprano\" {{ \\voiceOne \\soprano{suffix} }}\n"
            ));
            s.push_str(&format!(
                "      \\new Voice = \"alto\" {{ \\voiceTwo \\alto{suffix} }}\n"
            ));
        } else {
            s.push_str(&format!(
                "      \\new Voice = \"soprano\" {{ \\soprano{suffix} }}\n"
            ));
        }
        s.push_str("    >>\n");

        if let LyricPlacement::Interlinear = lyrics {
            s.push_str(&lyric_lines);
        }

        // Lower staff: tenor and bass, bass clef, split stems.
        if has(Voice::Tenor) || has(Voice::Bass) {
            s.push_str(&format!(
                "    \\new Staff <<\n      \\global{suffix}\n      \\clef bass\n"
            ));
            match (has(Voice::Tenor), has(Voice::Bass)) {
                (true, true) => {
                    s.push_str(&format!(
                        "      \\new Voice = \"tenor\" {{ \\voiceOne \\tenor{suffix} }}\n"
                    ));
                    s.push_str(&format!(
                        "      \\new Voice = \"bass\" {{ \\voiceTwo \\bass{suffix} }}\n"
                    ));
                }
                (true, false) => s.push_str(&format!(
                    "      \\new Voice = \"tenor\" {{ \\tenor{suffix} }}\n"
                )),
                (false, true) => s.push_str(&format!(
                    "      \\new Voice = \"bass\" {{ \\bass{suffix} }}\n"
                )),
                (false, false) => unreachable!(),
            }
            s.push_str("    >>\n");
        }

        if let LyricPlacement::BlockBelow = lyrics {
            s.push_str(&lyric_lines);
        }

        s.push_str("  >>\n  \\layout { }\n");
        if let Some(tempo) = midi {
            s.push_str(&format!("  \\midi {{ \\tempo 4 = {tempo} }}\n"));
        }
        s.push_str("}\n");
        s
    }
}
