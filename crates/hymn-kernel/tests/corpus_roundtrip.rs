//! Seed-corpus round-trip tests (EPIC-04 Phase 3b). The YAML files enter the
//! test binary through `include_str!` — via the compiler, not a filesystem read
//! — so the kernel stays path-free while still proving the schema doc and the
//! codec agree on real corpus files.
//!
//! Runs only under `--features full` (empty otherwise, so plain `cargo test`
//! still compiles this file to nothing).
#![cfg(feature = "codec-yaml")]

use hymn_kernel::codec::Yaml;
use hymn_kernel::hymn::Hymn;
use hymn_kernel::tune::duration::Dur;

const AMAZING_GRACE: &str = include_str!("../../../corpus/texts/amazing-grace.yaml");
const WHILE_SHEPHERDS: &str = include_str!("../../../corpus/texts/while-shepherds-watched.yaml");
const AZMON: &str = include_str!("../../../corpus/tunes/azmon.yaml");
const WINCHESTER_OLD: &str = include_str!("../../../corpus/tunes/winchester-old.yaml");
const AZMON_SATB: &str = include_str!("../../../corpus/arrangements/azmon/azmon-satb.yaml");
const PAIRING: &str = include_str!("../../../corpus/pairings/amazing-grace-azmon.yaml");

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
fn seed_arrangement_round_trips() {
    let value = Yaml::arrangement_from_str(AZMON_SATB).expect("parses");
    let reemitted = Yaml::arrangement_to_string(&value).expect("emits");
    assert_eq!(Yaml::arrangement_from_str(&reemitted).unwrap(), value);
}

/// The carols that start on an upbeat in *Christmas Carols New and Old*
/// (1871), each with its pickup in 32nd notes.
struct UpbeatCarols;

impl UpbeatCarols {
    const ALL: [(&str, u32); 4] = [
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
    ];

    /// A duration counted in 32nd notes.
    fn ticks(d: Dur) -> u32 {
        assert_eq!(32 % d.den(), 0, "{d:?} is finer than a 32nd note");
        d.num() * 32 / d.den()
    }
}

#[test]
fn upbeat_carols_declare_the_pickup_the_book_prints() {
    for (yaml, pickup) in UpbeatCarols::ALL {
        let arr = Yaml::arrangement_from_str(yaml).expect("parses");
        assert_eq!(
            arr.pickup.map(UpbeatCarols::ticks),
            Some(pickup),
            "{}",
            arr.id
        );
        assert_eq!(arr.check(), vec![], "{}", arr.id);
    }
}

#[test]
fn upbeat_carols_hold_no_note_across_a_bar_line() {
    for (yaml, _) in UpbeatCarols::ALL {
        let arr = Yaml::arrangement_from_str(yaml).expect("parses");
        let bar = UpbeatCarols::ticks(arr.time.bar().unwrap());
        for (voice, melody) in arr.voices.iter() {
            // Where the next event starts inside its bar.
            let mut at = arr.pickup.map_or(0, |p| bar - UpbeatCarols::ticks(p));
            for (i, ev) in melody.phrases.iter().flat_map(|p| &p.events).enumerate() {
                at += UpbeatCarols::ticks(ev.dur());
                assert!(at <= bar, "{} {voice} event {i} crosses a bar line", arr.id);
                at %= bar;
            }
        }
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
