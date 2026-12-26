//! The player on a review page: it plays the music that the page shows, so that
//! a person can hear a wrong note.
//!
//! A browser cannot play MIDI, and a page opened from disk may not fetch a file.
//! So the notes stand in the page, straight from the arrangement, and a small
//! script plays them with the browser's own tones.

use std::fmt::Write as _;

use hymn_kernel::tune::Arrangement;
use hymn_kernel::tune::duration::Dur;
use hymn_kernel::tune::melody::{Event, Melody};

/// One tone. Times are in whole notes from the start of the hymn.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Tone {
    start: f64,
    length: f64,
    /// The MIDI key number; middle C is 60.
    key: i32,
}

impl Tone {
    /// The tones of one voice. Tied notes are one long tone; a tie into another
    /// pitch is an error in the file, so both notes sound.
    fn of(melody: &Melody) -> Vec<Tone> {
        let mut tones: Vec<Tone> = Vec::new();
        let mut at = 0.0;
        let mut is_tied = false;
        for event in melody.phrases.iter().flat_map(|phrase| &phrase.events) {
            let length = Self::whole_notes(event.dur());
            match event {
                Event::Rest { .. } => is_tied = false,
                Event::Note { pitch, tie, .. } => {
                    // The kernel counts from C0, MIDI from the C below it.
                    let key = pitch.abs_semitone() + 12;
                    match tones.last_mut() {
                        Some(last) if is_tied && last.key == key => last.length += length,
                        _ => tones.push(Tone {
                            start: at,
                            length,
                            key,
                        }),
                    }
                    is_tied = *tie;
                }
            }
            at += length;
        }
        tones
    }

    fn whole_notes(dur: Dur) -> f64 {
        f64::from(dur.num()) / f64::from(dur.den())
    }
}

/// Makes the player of a review page.
#[derive(Debug)]
pub struct Player;

impl Player {
    const SCRIPT: &'static str = include_str!("player.js");
    /// As in the MIDI files that LilyPond makes.
    const QUARTERS_PER_MINUTE: u16 = 90;

    /// The controls, the notes and the script. A page may have one player.
    pub fn html(arrangement: &Arrangement) -> String {
        let mut switches = String::new();
        let mut voices = Vec::new();
        for (voice, melody) in arrangement.voices.iter() {
            let _ = write!(
                switches,
                " <label><input type=\"checkbox\" checked> {voice}</label>"
            );
            let notes: Vec<String> = Tone::of(melody)
                .iter()
                .map(|t| format!("[{},{},{}]", t.start, t.length, t.key))
                .collect();
            voices.push(format!(
                "{{\"name\":\"{voice}\",\"notes\":[{}]}}",
                notes.join(",")
            ));
        }
        format!(
            "<div class=\"player\">\n\
             <button type=\"button\" class=\"play\">Play</button> \
             <button type=\"button\" class=\"stop\">Stop</button> \
             <label>Speed <select class=\"speed\"><option value=\"1\">normal</option>\
             <option value=\"0.5\">slow</option></select></label>{switches}\n\
             <script type=\"application/json\" class=\"notes\">\
             {{\"quartersPerMinute\":{},\"voices\":[{}]}}</script>\n\
             <script>\n{}</script>\n</div>\n",
            Self::QUARTERS_PER_MINUTE,
            voices.join(","),
            Self::SCRIPT
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::tests::Fixture as DraftFixture;
    use hymn_kernel::tune::melody::{Phrase, SlurFlag};
    use hymn_kernel::tune::pitch::{Pitch, Step};
    use hymn_kernel::tune::{Voice, Voicing};

    struct Fixture;

    impl Fixture {
        fn note(step: Step, octave: i8, tie: bool) -> Event {
            Event::Note {
                pitch: Pitch {
                    step,
                    alter: 0,
                    octave,
                },
                dur: Dur::quarter(),
                tie,
                slur: SlurFlag::None,
                fermata: false,
            }
        }

        fn tones(phrases: &[&[Event]]) -> Vec<(f64, f64, i32)> {
            let phrases = phrases.iter().map(|p| Phrase::new(p.to_vec())).collect();
            let tones = Tone::of(&Melody::new(phrases));
            tones.iter().map(|t| (t.start, t.length, t.key)).collect()
        }
    }

    #[test]
    fn player_tone_of_counts_time_and_uses_midi_keys() {
        let rest = Event::Rest {
            dur: Dur::quarter(),
        };
        let a = Fixture::note(Step::A, 4, false);
        let c = Fixture::note(Step::C, 4, false);
        assert_eq!(
            Fixture::tones(&[&[a, rest], &[c]]),
            [(0.0, 0.25, 69), (0.5, 0.25, 60)]
        );
    }

    #[test]
    fn player_tone_of_makes_tied_notes_one_tone_even_across_phrases() {
        let tied = Fixture::note(Step::C, 4, true);
        let last = Fixture::note(Step::C, 4, false);
        assert_eq!(
            Fixture::tones(&[&[tied, tied], &[last, last]]),
            [(0.0, 0.75, 60), (0.75, 0.25, 60)]
        );
    }

    #[test]
    fn player_tone_of_keeps_notes_apart_when_a_tie_goes_wrong() {
        let tied = Fixture::note(Step::C, 4, true);
        let other = Fixture::note(Step::D, 4, false);
        let rest = Event::Rest {
            dur: Dur::quarter(),
        };
        assert_eq!(Fixture::tones(&[&[tied, other]]).len(), 2);
        let last = Fixture::note(Step::C, 4, false);
        assert_eq!(
            Fixture::tones(&[&[tied, rest, last]]),
            [(0.0, 0.25, 60), (0.5, 0.25, 60)]
        );
    }

    #[test]
    fn player_player_html_has_a_switch_for_each_voice_there_is() {
        let mut arrangement = DraftFixture::draft(&[]).arrangement;
        let tune = Melody::new(vec![Phrase::new(vec![Fixture::note(Step::C, 4, false)])]);
        arrangement.voices = [Voice::Soprano, Voice::Alto, Voice::Tenor, Voice::Bass]
            .into_iter()
            .fold(Voicing::new(), |all, voice| all.with(voice, tune.clone()));
        let html = Player::html(&arrangement);
        assert_eq!(html.matches("type=\"checkbox\"").count(), 4);
        assert!(
            html.contains("{\"name\":\"bass\",\"notes\":[[0,0.25,60]]}"),
            "{html}"
        );
        arrangement.voices = Voicing::new().with(Voice::Soprano, tune);
        let html = Player::html(&arrangement);
        assert_eq!(html.matches("type=\"checkbox\"").count(), 1);
        assert!(!html.contains("alto"));
    }
}
