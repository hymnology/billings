//! The MusicXML mapper against real music (EPIC-07 Phase 2a): every four-voice
//! arrangement in the corpus is written out as MusicXML the way Audiveris does
//! it, read back, and compared note by note.
//!
//! The corpus enters through `include_str!`, so the kernel stays path-free.
#![cfg(all(feature = "codec-yaml", feature = "import-musicxml"))]

use std::collections::BTreeMap;

use hymn_kernel::codec::Yaml;
use hymn_kernel::import::{ImportedSetting, MusicXml};
use hymn_kernel::tune::duration::{Dur, Key, Mode};
use hymn_kernel::tune::melody::{Event, Melody, SlurFlag};
use hymn_kernel::tune::{Arrangement, Voice};

/// The four-voice settings of the corpus.
struct Corpus;

macro_rules! arrangements {
    ($($path:literal),* $(,)?) => {
        [$(($path, include_str!(concat!("../../../corpus/arrangements/", $path)))),*]
    };
}

impl Corpus {
    const SETTINGS: [(&str, &str); 12] = arrangements![
        "a-virgin-unspotted/a-virgin-unspotted-stainer.yaml",
        "azmon/azmon-satb.yaml",
        "come-tune-your-heart/come-tune-your-heart-ouseley.yaml",
        "come-ye-lofty/come-ye-lofty-elvey.yaml",
        "god-rest-you-merry/god-rest-you-merry-stainer.yaml",
        "in-dulci-jubilo/in-dulci-jubilo-stainer.yaml",
        "jesu-hail-o-god-most-holy/jesu-hail-o-god-most-holy-stainer.yaml",
        "sleep-holy-babe/sleep-holy-babe-dykes.yaml",
        "tempus-adest-floridum/tempus-adest-floridum-stainer.yaml",
        "the-first-nowell/the-first-nowell-stainer.yaml",
        "the-manger-throne/the-manger-throne-stainer.yaml",
        "winchester-old/winchester-old-satb.yaml",
    ];
}

/// Writes an arrangement as one part with two staves. Voices 1 and 2 stand on
/// the upper staff, 5 and 6 on the lower one.
struct Writer {
    /// Ticks to a quarter note.
    divisions: u32,
    /// Put two voices of one staff on one stem when they move together, as
    /// hymnals print them and Audiveris reads them.
    share_stems: bool,
}

/// One event cut to a measure, in ticks.
#[derive(Clone)]
struct Piece {
    start: u32,
    end: u32,
    event: Event,
    /// Slur ends that belong to this note.
    slur: (bool, bool),
}

impl Writer {
    fn ticks(&self, dur: Dur) -> u32 {
        let whole = self.divisions * 4;
        assert_eq!(whole % dur.den(), 0, "the grid is fine enough");
        dur.num() * (whole / dur.den())
    }

    /// The voice's events, sorted into measures. `None` when a note crosses a
    /// bar line, which no printed measure can show.
    fn measures(&self, a: &Arrangement, melody: &Melody) -> Option<BTreeMap<u32, Vec<Piece>>> {
        let bar = self.ticks(a.time.bar().unwrap());
        // Shift the clock so that an upbeat ends on a bar line.
        let shift = a.pickup.map_or(0, |p| bar - self.ticks(p));
        let mut now = shift;
        let mut out: BTreeMap<u32, Vec<Piece>> = BTreeMap::new();
        let events: Vec<Event> = melody
            .phrases
            .iter()
            .flat_map(|p| p.events.clone())
            .collect();
        for (i, event) in events.iter().enumerate() {
            let ticks = self.ticks(event.dur());
            let next = matches!(
                events.get(i + 1),
                Some(Event::Note {
                    slur: SlurFlag::Continue,
                    ..
                })
            );
            let slur = match event {
                Event::Note { slur, .. } => (
                    *slur != SlurFlag::Continue && next,
                    *slur == SlurFlag::Continue && !next,
                ),
                Event::Rest { .. } => (false, false),
            };
            let measure = now / bar;
            if (now + ticks - 1) / bar != measure {
                return None;
            }
            let start = now % bar - if measure == 0 { shift } else { 0 };
            out.entry(measure).or_default().push(Piece {
                start,
                end: start + ticks,
                event: *event,
                slur,
            });
            now += ticks;
        }
        Some(out)
    }

    fn note(piece: &Piece, voice: u8, staff: u8, chord: bool) -> String {
        let mut marks = String::new();
        let mut tie = "";
        let what = match piece.event {
            Event::Rest { .. } => "<rest/>".to_string(),
            Event::Note {
                pitch,
                tie: tied,
                fermata,
                ..
            } => {
                if tied {
                    tie = "<tie type=\"start\"/>";
                }
                if piece.slur.0 {
                    marks += "<slur number=\"1\" type=\"start\"/>";
                }
                if piece.slur.1 {
                    marks += "<slur number=\"1\" type=\"stop\"/>";
                }
                if fermata {
                    marks += "<fermata/>";
                }
                format!(
                    "<pitch><step>{:?}</step><alter>{}</alter><octave>{}</octave></pitch>",
                    pitch.step, pitch.alter, pitch.octave
                )
            }
        };
        let stem = if matches!(voice, 1 | 5) { "up" } else { "down" };
        format!(
            "<note>{}{what}<duration>{}</duration>{tie}<voice>{voice}</voice>\
             <stem>{stem}</stem><staff>{staff}</staff><notations>{marks}</notations></note>",
            if chord { "<chord/>" } else { "" },
            piece.end - piece.start,
        )
    }

    /// Whether two pieces can stand on one stem.
    fn one_stem(a: &Piece, b: &Piece) -> bool {
        let height = |p: &Piece| match p.event {
            Event::Note { pitch, .. } => Some(
                i32::from(pitch.octave) * 12
                    + i32::from(pitch.step.natural_semitone())
                    + i32::from(pitch.alter),
            ),
            Event::Rest { .. } => None,
        };
        let fermata = |p: &Piece| matches!(p.event, Event::Note { fermata: true, .. });
        (a.start, a.end, a.slur, fermata(a)) == (b.start, b.end, b.slur, fermata(b))
            && height(a).zip(height(b)).is_some_and(|(a, b)| a > b)
    }

    fn write(&self, a: &Arrangement) -> Option<String> {
        const SCORE: [(Voice, Voice, u8); 2] = [
            (Voice::Soprano, Voice::Alto, 1),
            (Voice::Tenor, Voice::Bass, 2),
        ];
        let mut staves = Vec::new();
        for (upper, lower, staff) in SCORE {
            staves.push((
                self.measures(a, a.voices.get(upper)?)?,
                self.measures(a, a.voices.get(lower)?)?,
                staff,
            ));
        }
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<!DOCTYPE \
             score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0.3 Partwise//EN\" \
             \"http://www.musicxml.org/dtds/partwise.dtd\">\n<score-partwise><part id=\"P1\">",
        );
        for number in staves[0].0.keys() {
            xml += &format!("<measure number=\"{number}\"");
            if *number == 0 && a.pickup.is_some() {
                xml += " implicit=\"yes\"";
            }
            xml += ">";
            if Some(number) == staves[0].0.keys().next() {
                xml += &format!(
                    "<attributes><divisions>{}</divisions><key><fifths>{}</fifths>\
                     <mode>{}</mode></key><time><beats>{}</beats><beat-type>{}</beat-type>\
                     </time><staves>2</staves></attributes>",
                    self.divisions,
                    Self::fifths(a.key),
                    if a.key.mode == Mode::Minor {
                        "minor"
                    } else {
                        "major"
                    },
                    a.time.beats,
                    a.time.unit
                );
            }
            for (upper, lower, staff) in &staves {
                let (first, second) = if *staff == 1 { (1, 2) } else { (5, 6) };
                let (upper, mut lower) = (&upper[number], lower.get(number)?.clone());
                let mut at = 0;
                for piece in upper {
                    xml += &Self::note(piece, first, *staff, false);
                    let mate = lower
                        .iter()
                        .position(|l| self.share_stems && Self::one_stem(piece, l));
                    if let Some(mate) = mate {
                        xml += &Self::note(&lower.remove(mate), first, *staff, true);
                    }
                    at = piece.end;
                }
                xml += &format!("<backup><duration>{at}</duration></backup>");
                at = 0;
                for piece in &lower {
                    if piece.start > at {
                        let hole = piece.start - at;
                        xml += &format!("<forward><duration>{hole}</duration></forward>");
                    }
                    xml += &Self::note(piece, second, *staff, false);
                    at = piece.end;
                }
                if at > 0 {
                    xml += &format!("<backup><duration>{at}</duration></backup>");
                }
            }
            xml += "</measure>";
        }
        Some(xml + "</part></score-partwise>")
    }

    /// Sharps minus flats of a key, found by trying them all.
    fn fifths(key: Key) -> i32 {
        const MAJOR: [&str; 15] = [
            "Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#",
        ];
        const MINOR: [&str; 15] = [
            "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#", "G#", "D#", "A#",
        ];
        let sign = match key.tonic.alter {
            -1 => "b",
            1 => "#",
            _ => "",
        };
        let name = format!("{:?}{sign}", key.tonic.step);
        let names = if key.mode == Mode::Minor {
            MINOR
        } else {
            MAJOR
        };
        let place = names.iter().position(|n| *n == name).unwrap();
        i32::try_from(place).unwrap() - 7
    }
}

/// The one check, for both ways of writing the stems.
struct RoundTrip;

impl RoundTrip {
    fn flat(melody: &Melody) -> Vec<Event> {
        melody
            .phrases
            .iter()
            .flat_map(|p| p.events.clone())
            .collect()
    }

    fn check(share_stems: bool) {
        let writer = Writer {
            divisions: 24,
            share_stems,
        };
        let mut checked = Vec::new();
        for (path, yaml) in Corpus::SETTINGS {
            let a = Yaml::arrangement_from_str(yaml).expect(path);
            let Some(xml) = writer.write(&a) else {
                continue;
            };
            let s: ImportedSetting = MusicXml::setting_from_str(&xml).expect(path);
            assert_eq!(s.key, Some(a.key), "{path}");
            assert_eq!(s.time, Some(a.time), "{path}");
            assert_eq!(s.pickup, a.pickup, "{path}");
            let voices = s.voicing.as_ref().expect(path);
            for (voice, melody) in a.voices.iter() {
                let got = voices.get(voice).expect(path);
                assert_eq!(Self::flat(got), Self::flat(melody), "{path} {voice}");
            }
            // The imported voices make a well-formed arrangement as they are.
            let imported = Arrangement {
                voices: voices.clone(),
                ..a
            };
            assert_eq!(imported.check(), [], "{path}");
            assert_eq!(s.notes, [], "{path}");
            checked.push(path);
        }
        assert_eq!(
            checked.len(),
            Corpus::SETTINGS.len(),
            "checked: {checked:?}"
        );
    }
}

#[test]
fn corpus_arrangements_survive_separate_stems() {
    RoundTrip::check(false);
}

#[test]
fn corpus_arrangements_survive_shared_stems() {
    RoundTrip::check(true);
}
