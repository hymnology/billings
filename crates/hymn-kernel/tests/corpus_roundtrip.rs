//! Seed-corpus round-trip tests (EPIC-04 Phase 3b). The YAML files enter the
//! test binary through `include_str!` — via the compiler, not a filesystem read
//! — so the kernel stays path-free while still proving the schema doc and the
//! codec agree on real corpus files.
//!
//! Runs only under `--features full` (empty otherwise, so plain `cargo test`
//! still compiles this file to nothing).
#![cfg(feature = "codec-yaml")]

use hymn_kernel::codec::Yaml;
use hymn_kernel::hymn::{Hymn, PairingPolicy};
use hymn_kernel::text::meter::Meter;
use hymn_kernel::tune::Voice;
use hymn_kernel::tune::duration::Dur;
use hymn_kernel::tune::melody::Event;
use hymn_kernel::tune::pitch::Step;

const AMAZING_GRACE: &str = include_str!("../../../corpus/texts/amazing-grace.yaml");
const WHILE_SHEPHERDS: &str = include_str!("../../../corpus/texts/while-shepherds-watched.yaml");
const AZMON: &str = include_str!("../../../corpus/tunes/azmon.yaml");
const WINCHESTER_OLD: &str = include_str!("../../../corpus/tunes/winchester-old.yaml");
const AZMON_SATB: &str = include_str!("../../../corpus/arrangements/azmon/azmon-satb.yaml");
const WINCHESTER_SATB: &str =
    include_str!("../../../corpus/arrangements/winchester-old/winchester-old-satb.yaml");
const WINCHESTER_UNISON: &str =
    include_str!("../../../corpus/arrangements/winchester-old/winchester-old-unison.yaml");
const PAIRING: &str = include_str!("../../../corpus/pairings/amazing-grace-azmon.yaml");
const WINCHESTER_PAIRING: &str =
    include_str!("../../../corpus/pairings/while-shepherds-winchester.yaml");

#[test]
fn seed_texts_round_trip() {
    for s in [AMAZING_GRACE, WHILE_SHEPHERDS] {
        let value = Yaml::text_from_str(s).expect("parses");
        let reemitted = Yaml::text_to_string(&value).expect("emits");
        assert_eq!(Yaml::text_from_str(&reemitted).unwrap(), value);
    }
}

#[test]
fn seed_tunes_round_trip() {
    for s in [AZMON, WINCHESTER_OLD] {
        let value = Yaml::tune_from_str(s).expect("parses");
        let reemitted = Yaml::tune_to_string(&value).expect("emits");
        assert_eq!(Yaml::tune_from_str(&reemitted).unwrap(), value);
    }
}

#[test]
fn seed_arrangements_round_trip() {
    for s in [AZMON_SATB, WINCHESTER_SATB, WINCHESTER_UNISON] {
        let value = Yaml::arrangement_from_str(s).expect("parses");
        let reemitted = Yaml::arrangement_to_string(&value).expect("emits");
        assert_eq!(Yaml::arrangement_from_str(&reemitted).unwrap(), value);
    }
}

/// The settings that start on an upbeat in their printed source, each with its
/// pickup in 32nd notes.
struct UpbeatTunes;

impl UpbeatTunes {
    const ALL: [(&str, u32); 9] = [
        (AZMON_SATB, 16),
        (WINCHESTER_SATB, 8),
        (WINCHESTER_UNISON, 8),
        (
            include_str!(
                "../../../corpus/arrangements/god-rest-you-merry/god-rest-you-merry-stainer.yaml"
            ),
            8,
        ),
        (
            include_str!(
                "../../../corpus/arrangements/a-virgin-unspotted/a-virgin-unspotted-stainer.yaml"
            ),
            8,
        ),
        (
            include_str!(
                "../../../corpus/arrangements/the-first-nowell/the-first-nowell-stainer.yaml"
            ),
            8,
        ),
        (
            include_str!(
                "../../../corpus/arrangements/in-dulci-jubilo/in-dulci-jubilo-stainer.yaml"
            ),
            4,
        ),
        (
            include_str!(
                "../../../corpus/arrangements/come-tune-your-heart/come-tune-your-heart-ouseley.yaml"
            ),
            16,
        ),
        (
            include_str!(
                "../../../corpus/arrangements/the-manger-throne/the-manger-throne-stainer.yaml"
            ),
            8,
        ),
    ];

    /// A duration counted in 32nd notes.
    fn ticks(d: Dur) -> u32 {
        assert_eq!(32 % d.den(), 0, "{d:?} is finer than a 32nd note");
        d.num() * 32 / d.den()
    }
}

/// Checks a setting's notes against its bar lines.
struct BarLines;

impl BarLines {
    /// Panics when a note of the arrangement in `yaml` crosses a bar line.
    fn assert_clear(yaml: &str) {
        let arr = Yaml::arrangement_from_str(yaml).expect("parses");
        let bar = UpbeatTunes::ticks(arr.time.bar().unwrap());
        for (voice, melody) in arr.voices.iter() {
            // Where the next event starts inside its bar.
            let mut at = arr.pickup.map_or(0, |p| bar - UpbeatTunes::ticks(p));
            for (i, ev) in melody.phrases.iter().flat_map(|p| &p.events).enumerate() {
                at += UpbeatTunes::ticks(ev.dur());
                assert!(at <= bar, "{} {voice} event {i} crosses a bar line", arr.id);
                at %= bar;
            }
        }
    }
}

/// Reads the opening of a corpus tune.
struct Incipit;

impl Incipit {
    /// The first `n` notes of the tune in `yaml`, rests left out.
    fn steps(yaml: &str, n: usize) -> Vec<Step> {
        let tune = Yaml::tune_from_str(yaml).expect("parses");
        tune.melody
            .phrases
            .iter()
            .flat_map(|p| &p.events)
            .filter_map(|ev| match ev {
                Event::Note { pitch, .. } => Some(pitch.step),
                Event::Rest { .. } => None,
            })
            .take(n)
            .collect()
    }
}

#[test]
fn azmon_opens_with_its_published_incipit() {
    // Hymnary.org gives AZMON as 51122 32123 34325; in A major that is:
    use Step::{A, B, C, D, E};
    assert_eq!(
        Incipit::steps(AZMON, 15),
        [E, A, A, B, B, C, B, A, B, C, C, D, C, B, E]
    );
}

#[test]
fn winchester_old_opens_with_its_published_incipit() {
    // Hymnary.org gives WINCHESTER OLD as 13321 443...; in F major that is:
    use Step::{A, B, F, G};
    assert_eq!(Incipit::steps(WINCHESTER_OLD, 8), [F, A, A, G, F, B, B, A]);
}

#[test]
fn seed_settings_sing_their_tune_in_the_soprano() {
    for (setting, tune) in [
        (AZMON_SATB, AZMON),
        (WINCHESTER_SATB, WINCHESTER_OLD),
        (WINCHESTER_UNISON, WINCHESTER_OLD),
    ] {
        let arr = Yaml::arrangement_from_str(setting).expect("parses");
        let tune = Yaml::tune_from_str(tune).expect("parses");
        assert_eq!(arr.part(Voice::Soprano), Some(&tune.melody), "{}", arr.id);
    }
}

#[test]
fn while_shepherds_pairs_with_the_four_voice_winchester_old() {
    let record = Yaml::pairing_from_str(WINCHESTER_PAIRING).unwrap();
    let arrangement = Yaml::arrangement_from_str(WINCHESTER_SATB).unwrap();
    assert_eq!(record.arrangement, arrangement.id);
    assert_eq!(arrangement.voices.iter().count(), 4);

    let hymn = Hymn::pair_with_splits(
        record.id,
        Yaml::text_from_str(WHILE_SHEPHERDS).unwrap(),
        Yaml::tune_from_str(WINCHESTER_OLD).unwrap(),
        arrangement,
        record.policy,
        record.splits,
    )
    .expect("pairs");
    assert_eq!(hymn.validate(), vec![]);
}

#[test]
fn upbeat_tunes_declare_the_pickup_the_book_prints() {
    for (yaml, pickup) in UpbeatTunes::ALL {
        let arr = Yaml::arrangement_from_str(yaml).expect("parses");
        assert_eq!(
            arr.pickup.map(UpbeatTunes::ticks),
            Some(pickup),
            "{}",
            arr.id
        );
        assert_eq!(arr.check(), vec![], "{}", arr.id);
    }
}

#[test]
fn upbeat_tunes_hold_no_note_across_a_bar_line() {
    for (yaml, _) in UpbeatTunes::ALL {
        BarLines::assert_clear(yaml);
    }
}

#[test]
fn pairing_record_realizes_into_a_valid_hymn() {
    // The whole loop: four YAML files -> aggregates -> pair() -> a clean Hymn.
    let text = Yaml::text_from_str(AMAZING_GRACE).unwrap();
    let tune = Yaml::tune_from_str(AZMON).unwrap();
    let arrangement = Yaml::arrangement_from_str(AZMON_SATB).unwrap();
    let record = Yaml::pairing_from_str(PAIRING).unwrap();

    // The pairing's ids must match the aggregates it names.
    assert_eq!(record.text, text.id);
    assert_eq!(record.tune, tune.id);
    assert_eq!(record.arrangement, arrangement.id);

    let hymn = Hymn::pair_with_splits(
        record.id,
        text,
        tune,
        arrangement,
        record.policy,
        record.splits,
    )
    .expect("pairs");
    assert_eq!(hymn.validate(), vec![]);
}

/// The carols from the 1871 book whose later stanzas fit the tune only with
/// help: a note split, a word sung short, or a closing phrase sung twice.
struct SplitCarols;

impl SplitCarols {
    /// Text, tune, arrangement and pairing file of each carol.
    const ALL: [[&str; 4]; 7] = [
        [
            include_str!("../../../corpus/texts/come-ye-lofty.yaml"),
            include_str!("../../../corpus/tunes/come-ye-lofty.yaml"),
            include_str!("../../../corpus/arrangements/come-ye-lofty/come-ye-lofty-elvey.yaml"),
            include_str!("../../../corpus/pairings/come-ye-lofty-elvey.yaml"),
        ],
        [
            include_str!("../../../corpus/texts/a-virgin-unspotted.yaml"),
            include_str!("../../../corpus/tunes/a-virgin-unspotted.yaml"),
            include_str!(
                "../../../corpus/arrangements/a-virgin-unspotted/a-virgin-unspotted-stainer.yaml"
            ),
            include_str!("../../../corpus/pairings/a-virgin-unspotted-stainer.yaml"),
        ],
        [
            include_str!("../../../corpus/texts/sleep-holy-babe.yaml"),
            include_str!("../../../corpus/tunes/sleep-holy-babe.yaml"),
            include_str!("../../../corpus/arrangements/sleep-holy-babe/sleep-holy-babe-dykes.yaml"),
            include_str!("../../../corpus/pairings/sleep-holy-babe-dykes.yaml"),
        ],
        [
            include_str!("../../../corpus/texts/come-tune-your-heart.yaml"),
            include_str!("../../../corpus/tunes/come-tune-your-heart.yaml"),
            include_str!(
                "../../../corpus/arrangements/come-tune-your-heart/come-tune-your-heart-ouseley.yaml"
            ),
            include_str!("../../../corpus/pairings/come-tune-your-heart-ouseley.yaml"),
        ],
        [
            include_str!("../../../corpus/texts/the-first-nowell.yaml"),
            include_str!("../../../corpus/tunes/the-first-nowell.yaml"),
            include_str!(
                "../../../corpus/arrangements/the-first-nowell/the-first-nowell-stainer.yaml"
            ),
            include_str!("../../../corpus/pairings/the-first-nowell-stainer.yaml"),
        ],
        [
            include_str!("../../../corpus/texts/good-christian-men-rejoice.yaml"),
            include_str!("../../../corpus/tunes/in-dulci-jubilo.yaml"),
            include_str!(
                "../../../corpus/arrangements/in-dulci-jubilo/in-dulci-jubilo-stainer.yaml"
            ),
            include_str!("../../../corpus/pairings/good-christian-men-rejoice-stainer.yaml"),
        ],
        [
            include_str!("../../../corpus/texts/like-silver-lamps-in-a-distant-shrine.yaml"),
            include_str!("../../../corpus/tunes/the-manger-throne.yaml"),
            include_str!(
                "../../../corpus/arrangements/the-manger-throne/the-manger-throne-stainer.yaml"
            ),
            include_str!("../../../corpus/pairings/the-manger-throne-stainer.yaml"),
        ],
    ];
}

#[test]
fn split_carols_sing_words_under_every_stanza() {
    for [text, tune, arrangement, pairing] in SplitCarols::ALL {
        let record = Yaml::pairing_from_str(pairing).expect("parses");
        let slug = record.id.clone();
        // An irregular meter always needs `Force`; every other carol is strict.
        let text = Yaml::text_from_str(text).expect("parses");
        assert_eq!(
            record.policy == PairingPolicy::Strict,
            text.meter != Meter::Irregular,
            "{slug}"
        );
        let hymn = Hymn::pair_with_splits(
            record.id,
            text,
            Yaml::tune_from_str(tune).expect("parses"),
            Yaml::arrangement_from_str(arrangement).expect("parses"),
            record.policy,
            record.splits,
        )
        .unwrap_or_else(|e| panic!("{slug}: {e}"));
        assert_eq!(
            hymn.alignment().stanzas.len(),
            hymn.text().stanzas.len(),
            "{slug}"
        );
    }
}

#[test]
fn split_carols_hold_no_note_across_a_bar_line() {
    for [_, _, arrangement, _] in SplitCarols::ALL {
        BarLines::assert_clear(arrangement);
    }
}

#[test]
fn split_carols_sing_their_tune_in_the_soprano() {
    for [_, tune, arrangement, _] in SplitCarols::ALL {
        let arr = Yaml::arrangement_from_str(arrangement).expect("parses");
        let tune = Yaml::tune_from_str(tune).expect("parses");
        assert_eq!(arr.part(Voice::Soprano), Some(&tune.melody), "{}", arr.id);
    }
}
