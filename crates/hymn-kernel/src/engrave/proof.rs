//! The proof sheet: recognized music, set the way its source prints it.
//!
//! A reviewer compares it with the scan, so it keeps the source's lines, pages
//! and bars, also where a bar was read too short or too long, and it numbers
//! every bar. A beam or a slur shows which notes were read as one syllable. It has
//! no words. It is a working copy, not a hymn plate; that is
//! [`Lily::engrave`].

use crate::tune::duration::Dur;
use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
use crate::tune::{Arrangement, PrintedSystem};

use super::beams::Beams;
use super::{EngraveOptions, Lily, LilySource, LyricPlacement, Paper};

impl Lily {
    /// Set one page of the source again: the `systems` with this page number,
    /// line for line. Their measures count from the start of the music.
    /// Pure and deterministic, like [`Lily::engrave`].
    ///
    /// `None` when the source has no music on that page, or when the durations
    /// before it are too long to count.
    pub fn proof(arr: &Arrangement, systems: &[PrintedSystem], page: u32) -> Option<LilySource> {
        let first = systems.iter().position(|s| s.page == page)?;
        let count = systems[first..].iter().take_while(|s| s.page == page);
        let end = first + count.count();
        let lengths = |systems: &[PrintedSystem]| {
            systems
                .iter()
                .flat_map(|s| &s.measures)
                .try_fold(Dur::zero(), |sum, d| sum.checked_add(*d))
        };
        let from = lengths(&systems[..first])?;
        let to = from.checked_add(lengths(&systems[first..end])?)?;
        let bar_number = 1 + systems[..first]
            .iter()
            .map(|s| s.measures.len())
            .sum::<usize>();

        let opts = EngraveOptions::default();
        let mut out = Self::preamble(opts.version, Paper::A4, opts.staff_size);
        // As high as the music needs, so that a viewer shows no empty paper.
        out.push_str("\\paper { page-breaking = #ly:one-page-breaking  tagline = ##f }\n\n");
        out.push_str(&Self::proof_global(
            arr,
            &systems[first..end],
            bar_number,
            end == systems.len(),
        ));
        for (voice, name) in super::score::VOICES {
            if let Some(melody) = arr.part(voice) {
                let events = Self::events_between(melody, from, to)?;
                let melody = Melody::new(vec![Phrase::new(events)]);
                let marks = Beams::as_read().marks(&melody);
                let line = Self::render_phrase(&melody.phrases[0], &marks[0]);
                out.push_str(&format!("{name} = {{\n    {line}\n}}\n\n"));
            }
        }
        out.push_str(&Self::score_block(
            arr,
            &[],
            "",
            LyricPlacement::Interlinear,
            "",
            None,
        ));
        Some(LilySource::from_raw(out))
    }

    /// The key, the printed time signature, and one hidden time signature for
    /// each measure, so that every bar line stands where the source has it.
    fn proof_global(
        arr: &Arrangement,
        systems: &[PrintedSystem],
        bar_number: usize,
        is_end: bool,
    ) -> String {
        let mut out = format!(
            "global = {{\n  \\key {}\n\
             \x20 \\set Score.barNumberVisibility = #all-bar-numbers-visible\n\
             \x20 \\set Score.autoBeaming = ##f\n\
             \x20 \\override Score.BarNumber.break-visibility = ##(#f #t #t)\n\
             \x20 \\override Score.NonMusicalPaperColumn.line-break-permission = ##f\n\
             \x20 \\bar \"\"\n\
             \x20 \\once \\override Staff.TimeSignature.stencil = #(lambda (grob)\n\
             \x20   (grob-interpret-markup grob #{{ \\markup \\compound-meter #'({} {}) #}}))\n",
            Self::key(&arr.key),
            arr.time.beats,
            arr.time.unit,
        );
        let mut number = bar_number;
        let mut is_first = true;
        for (i, system) in systems.iter().enumerate() {
            for measure in &system.measures {
                let (n, d) = (measure.num(), measure.den());
                if n > 0 {
                    let hide = if is_first {
                        ""
                    } else {
                        "\\once \\omit Staff.TimeSignature "
                    };
                    out.push_str(&format!(
                        "  \\set Score.currentBarNumber = #{number} {hide}\\time {n}/{d} s1*{n}/{d}\n"
                    ));
                    is_first = false;
                }
                number += 1;
            }
            if i + 1 < systems.len() {
                out.push_str("  \\break\n");
            }
        }
        out.push_str(if is_end {
            "  \\bar \"|.\"\n}\n\n"
        } else {
            "}\n\n"
        });
        out
    }

    /// The events of a melody that start in `from..to`. A slur that crosses an
    /// edge is cut there. `None` when a sum of durations does not fit.
    fn events_between(melody: &Melody, from: Dur, to: Dur) -> Option<Vec<Event>> {
        let mut at = Dur::zero();
        let mut events = Vec::new();
        for event in melody.phrases.iter().flat_map(|p| &p.events) {
            if from <= at && at < to {
                events.push(*event);
            }
            at = at.checked_add(event.dur())?;
        }
        let cut = |event: &mut Event, flag| {
            if let Event::Note { slur, .. } = event
                && *slur == flag
            {
                *slur = SlurFlag::None;
            }
        };
        let tail = events.iter().take_while(|e| {
            matches!(
                e,
                Event::Note {
                    slur: SlurFlag::Continue,
                    ..
                }
            )
        });
        let tail = tail.count();
        for event in &mut events[..tail] {
            cut(event, SlurFlag::Continue);
        }
        if let Some(last) = events.last_mut() {
            cut(last, SlurFlag::Start);
        }
        Some(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tune::duration::TimeSig;
    use crate::tune::pitch::{Pitch, Step};
    use crate::tune::{Voice, Voicing};

    struct Fixture;

    impl Fixture {
        fn dur(num: u32, den: u32) -> Dur {
            Dur::new(num, den).unwrap()
        }

        fn system(page: u32, measures: &[(u32, u32)]) -> PrintedSystem {
            PrintedSystem {
                page,
                measures: measures.iter().map(|&(n, d)| Self::dur(n, d)).collect(),
            }
        }

        /// A lone voice in 3/4 with these notes.
        fn melody(notes: &[(Step, (u32, u32), SlurFlag)]) -> Arrangement {
            let event = |&(step, (n, d), slur): &(Step, (u32, u32), SlurFlag)| Event::Note {
                pitch: Pitch {
                    step,
                    alter: 0,
                    octave: 4,
                },
                dur: Self::dur(n, d),
                tie: false,
                slur,
                fermata: false,
            };
            let melody = Melody::new(vec![Phrase::new(notes.iter().map(event).collect())]);
            let mut arr = Arrangement::azmon_satb();
            arr.time = TimeSig { beats: 3, unit: 4 };
            arr.pickup = Some(Self::dur(1, 4));
            arr.voices = Voicing::new().with(Voice::Soprano, melody);
            arr
        }
    }

    #[test]
    fn engrave_proof_lily_proof_keeps_lines_and_odd_bars() {
        use SlurFlag::None as N;
        // An upbeat, a bar that was read too short, and a full bar.
        let arr = Fixture::melody(&[
            (Step::C, (1, 4), N),
            (Step::D, (1, 2), N),
            (Step::E, (3, 4), N),
        ]);
        let systems = [
            Fixture::system(1, &[(1, 4), (1, 2)]),
            Fixture::system(1, &[(3, 4)]),
        ];
        let src = Lily::proof(&arr, &systems, 1).unwrap().into_string();
        let hidden = "\\once \\omit Staff.TimeSignature ";
        let bars = format!(
            "  \\set Score.currentBarNumber = #1 \\time 1/4 s1*1/4\n\
             \x20 \\set Score.currentBarNumber = #2 {hidden}\\time 1/2 s1*1/2\n\
             \x20 \\break\n\
             \x20 \\set Score.currentBarNumber = #3 {hidden}\\time 3/4 s1*3/4\n\
             \x20 \\bar \"|.\"\n}}\n"
        );
        assert!(src.contains(&bars), "{src}");
        // The time signature that prints is the real one.
        assert!(src.contains("\\compound-meter #'(3 4)"), "{src}");
        assert!(src.contains("soprano = {\n    c'4 d'2 e'2.\n}"), "{src}");
        assert!(!src.contains("\\partial"), "{src}");
        assert_eq!(src.matches('{').count(), src.matches('}').count());
    }

    #[test]
    fn engrave_proof_lily_proof_takes_one_page_and_cuts_its_slurs() {
        use SlurFlag::{Continue, None as N, Start};
        let arr = Fixture::melody(&[
            (Step::C, (3, 4), N),
            (Step::D, (3, 4), Start),
            (Step::E, (1, 2), Continue),
            (Step::F, (1, 4), N),
        ]);
        let systems = [
            Fixture::system(2, &[(3, 4), (3, 4)]),
            Fixture::system(4, &[(3, 4)]),
        ];
        let first = Lily::proof(&arr, &systems, 2).unwrap().into_string();
        assert!(first.contains("{\n    c'2. d'2.\n}"), "{first}");
        assert!(!first.contains("\\bar \"|.\""), "{first}");
        let last = Lily::proof(&arr, &systems, 4).unwrap().into_string();
        assert!(last.contains("{\n    e'2 f'4\n}"), "{last}");
        assert!(last.contains("currentBarNumber = #3"), "{last}");
        assert!(last.contains("\\bar \"|.\""), "{last}");
        assert_eq!(Lily::proof(&arr, &systems, 3), None);
    }

    #[test]
    fn engrave_proof_lily_proof_beams_what_was_read_as_one_syllable() {
        use SlurFlag::{Continue, None as N, Start};
        // The upbeat of the setting does not cut the beam.
        let arr = Fixture::melody(&[
            (Step::C, (1, 8), N),
            (Step::D, (1, 8), N),
            (Step::E, (1, 8), Start),
            (Step::F, (1, 8), Continue),
            (Step::G, (1, 4), N),
        ]);
        let systems = [Fixture::system(1, &[(3, 4)])];
        let src = Lily::proof(&arr, &systems, 1).unwrap().into_string();
        assert!(src.contains("{\n    c'8 d'8 e'8[ f'8] g'4\n}"), "{src}");
        assert!(src.contains("\\set Score.autoBeaming = ##f\n"), "{src}");
    }

    #[test]
    fn engrave_proof_lily_proof_counts_an_empty_measure_but_does_not_draw_it() {
        let arr = Fixture::melody(&[(Step::C, (3, 4), SlurFlag::None)]);
        let empty = PrintedSystem {
            page: 1,
            measures: vec![Dur::zero(), Fixture::dur(3, 4)],
        };
        let src = Lily::proof(&arr, &[empty], 1).unwrap().into_string();
        assert!(
            src.contains("  \\set Score.currentBarNumber = #2 \\time 3/4 s1*3/4\n"),
            "{src}"
        );
        assert!(!src.contains("s1*0"), "{src}");
    }
}
