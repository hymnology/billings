//! The `\score { }` block: voice music definitions and the two-staff
//! ChoirStaff (S+A upper with split stems, T+B lower) — the classic hymn plate.
//! A setting with fewer voices degrades gracefully (a lone soprano is one staff,
//! one voice, no stem splitting).

use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
use crate::tune::{Arrangement, Voice};

use super::pitchname;
use super::{EngraveOptions, LyricPlacement};

/// Render one phrase's events, computing each slur's closing point from the
/// following event (a `Continue` note closes the slur when the next event is
/// not another `Continue`).
fn render_phrase(phrase: &Phrase) -> String {
    let events = &phrase.events;
    let mut tokens = Vec::with_capacity(events.len());
    for (i, ev) in events.iter().enumerate() {
        let closes = matches!(ev, Event::Note { slur: SlurFlag::Continue, .. })
            && !matches!(
                events.get(i + 1),
                Some(Event::Note {
                    slur: SlurFlag::Continue,
                    ..
                })
            );
        tokens.push(pitchname::event(ev, closes));
    }
    tokens.join(" ")
}

fn render_melody(m: &Melody) -> String {
    m.phrases
        .iter()
        .map(render_phrase)
        .collect::<Vec<_>>()
        .join("\n    ")
}

/// The `soprano = { … }` … music variable definitions, one per present voice.
pub fn voice_definitions(arr: &Arrangement) -> String {
    let mut out = String::new();
    for (voice, name) in VOICES {
        if let Some(m) = arr.part(voice) {
            out.push_str(&format!("{name} = {{\n    {}\n}}\n\n", render_melody(m)));
        }
    }
    out
}

const VOICES: [(Voice, &str); 4] = [
    (Voice::Soprano, "soprano"),
    (Voice::Alto, "alto"),
    (Voice::Tenor, "tenor"),
    (Voice::Bass, "bass"),
];

/// The `\score { }` block referencing the voice and lyric variables.
pub fn score_block(arr: &Arrangement, lyric_vars: &[String], opts: &EngraveOptions) -> String {
    let has = |v: Voice| arr.part(v).is_some();

    let lyric_lines: String = lyric_vars
        .iter()
        .map(|v| format!("    \\new Lyrics \\lyricsto \"soprano\" \\{v}\n"))
        .collect();

    let mut s = String::from("\\score {\n  \\new ChoirStaff <<\n");

    // Upper staff: soprano, and alto beneath it with split stems if present.
    s.push_str("    \\new Staff <<\n      \\global\n");
    if has(Voice::Alto) {
        s.push_str("      \\new Voice = \"soprano\" { \\voiceOne \\soprano }\n");
        s.push_str("      \\new Voice = \"alto\" { \\voiceTwo \\alto }\n");
    } else {
        s.push_str("      \\new Voice = \"soprano\" { \\soprano }\n");
    }
    s.push_str("    >>\n");

    if let LyricPlacement::Interlinear = opts.lyrics {
        s.push_str(&lyric_lines);
    }

    // Lower staff: tenor and bass, bass clef, split stems.
    if has(Voice::Tenor) || has(Voice::Bass) {
        s.push_str("    \\new Staff <<\n      \\global\n      \\clef bass\n");
        match (has(Voice::Tenor), has(Voice::Bass)) {
            (true, true) => {
                s.push_str("      \\new Voice = \"tenor\" { \\voiceOne \\tenor }\n");
                s.push_str("      \\new Voice = \"bass\" { \\voiceTwo \\bass }\n");
            }
            (true, false) => s.push_str("      \\new Voice = \"tenor\" { \\tenor }\n"),
            (false, true) => s.push_str("      \\new Voice = \"bass\" { \\bass }\n"),
            (false, false) => unreachable!(),
        }
        s.push_str("    >>\n");
    }

    if let LyricPlacement::BlockBelow = opts.lyrics {
        s.push_str(&lyric_lines);
    }

    s.push_str("  >>\n  \\layout { }\n");
    if opts.midi {
        s.push_str(&format!("  \\midi {{ \\tempo 4 = {} }}\n", opts.midi_tempo));
    }
    s.push_str("}\n");
    s
}
