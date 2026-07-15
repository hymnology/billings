//! The eight public codec functions — `<aggregate>_{from_str,to_string}` — plus
//! the `x-` extension handling. Each takes/returns plain strings and a
//! [`CodecError`](super::CodecError); no path, no format-crate type crosses the
//! boundary.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_yaml_ng::{Mapping, Value};

use crate::hymn::PairingRecord;
use crate::hymnal::HymnalPlan;
use crate::text::HymnText;
use crate::tune::{Arrangement, Tune};

use super::CodecError;
use super::form;

/// Whether any mapping key anywhere in the document is an `x-` extension key.
fn has_extension_keys(v: &Value) -> bool {
    match v {
        Value::Mapping(m) => m.iter().any(|(k, val)| {
            k.as_str().is_some_and(|s| s.starts_with("x-")) || has_extension_keys(val)
        }),
        Value::Sequence(s) => s.iter().any(has_extension_keys),
        _ => false,
    }
}

/// Drop every `x-` extension key, recursively — the authoring escape hatch for
/// data the schema does not model.
fn strip_extension_keys(v: Value) -> Value {
    match v {
        Value::Mapping(m) => {
            let mut out = Mapping::new();
            for (k, val) in m {
                if k.as_str().is_some_and(|s| s.starts_with("x-")) {
                    continue;
                }
                out.insert(k, strip_extension_keys(val));
            }
            Value::Mapping(out)
        }
        Value::Sequence(s) => Value::Sequence(s.into_iter().map(strip_extension_keys).collect()),
        other => other,
    }
}

/// Deserialize a schema form, honoring the `x-` escape. Unknown non-`x-` fields
/// are errors *with a location* (the strict first pass reports it against the
/// original text); `x-` keys are stripped and the parse retried.
fn parse_form<F: DeserializeOwned>(s: &str) -> Result<F, CodecError> {
    match serde_yaml_ng::from_str::<F>(s) {
        Ok(form) => Ok(form),
        Err(first) => {
            // Structural re-parse to see whether the only trouble is `x-` keys.
            let value: Value = serde_yaml_ng::from_str(s)?;
            if !has_extension_keys(&value) {
                // A genuine typo/unknown field — return the located error.
                return Err(first.into());
            }
            let cleaned = serde_yaml_ng::to_string(&strip_extension_keys(value))?;
            serde_yaml_ng::from_str::<F>(&cleaned).map_err(Into::into)
        }
    }
}

fn emit<T: Serialize>(value: &T) -> Result<String, CodecError> {
    serde_yaml_ng::to_string(value).map_err(Into::into)
}

/// Parse a `HymnText` from its YAML form.
pub fn text_from_str(s: &str) -> Result<HymnText, CodecError> {
    form::text_from_form(&parse_form::<form::TextForm>(s)?).map_err(CodecError::message)
}

/// Emit a `HymnText` as YAML.
pub fn text_to_string(t: &HymnText) -> Result<String, CodecError> {
    emit(&form::text_to_form(t))
}

/// Parse a `Tune` from its YAML form.
pub fn tune_from_str(s: &str) -> Result<Tune, CodecError> {
    form::tune_from_form(&parse_form::<form::TuneForm>(s)?).map_err(CodecError::message)
}

/// Emit a `Tune` as YAML.
pub fn tune_to_string(t: &Tune) -> Result<String, CodecError> {
    emit(&form::tune_to_form(t))
}

/// Parse an `Arrangement` from its YAML form.
pub fn arrangement_from_str(s: &str) -> Result<Arrangement, CodecError> {
    form::arrangement_from_form(&parse_form::<form::ArrangementForm>(s)?)
        .map_err(CodecError::message)
}

/// Emit an `Arrangement` as YAML.
pub fn arrangement_to_string(a: &Arrangement) -> Result<String, CodecError> {
    emit(&form::arrangement_to_form(a))
}

/// Parse a `PairingRecord` from its YAML form.
pub fn pairing_from_str(s: &str) -> Result<PairingRecord, CodecError> {
    form::pairing_from_form(&parse_form::<form::PairingForm>(s)?).map_err(CodecError::message)
}

/// Emit a `PairingRecord` as YAML.
pub fn pairing_to_string(p: &PairingRecord) -> Result<String, CodecError> {
    emit(&form::pairing_to_form(p))
}

/// Parse a `HymnalPlan` from its YAML form.
pub fn hymnal_plan_from_str(s: &str) -> Result<HymnalPlan, CodecError> {
    form::hymnal_plan_from_form(&parse_form::<form::HymnalPlanForm>(s)?).map_err(CodecError::message)
}

/// Emit a `HymnalPlan` as YAML.
pub fn hymnal_plan_to_string(p: &HymnalPlan) -> Result<String, CodecError> {
    emit(&form::hymnal_plan_to_form(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::fixtures as texts;
    use crate::tune::fixtures as tunes;

    // --- Phase 2a: semantic-identity round trips, all four aggregates ---

    #[test]
    fn text_round_trips() {
        let original = texts::amazing_grace();
        let yaml = text_to_string(&original).unwrap();
        assert_eq!(text_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn text_with_refrain_and_no_title_round_trips() {
        let original = texts::while_shepherds_watched();
        let yaml = text_to_string(&original).unwrap();
        assert_eq!(text_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn tune_round_trips() {
        let original = tunes::azmon();
        let yaml = tune_to_string(&original).unwrap();
        assert_eq!(tune_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn arrangement_round_trips() {
        let original = tunes::azmon_satb();
        let yaml = arrangement_to_string(&original).unwrap();
        assert_eq!(arrangement_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn pairing_round_trips() {
        use crate::hymn::{HymnId, PairingPolicy, PairingRecord};
        use crate::text::TextId;
        use crate::tune::{ArrangementId, TuneId};
        let original = PairingRecord {
            id: HymnId::new("amazing-grace-azmon").unwrap(),
            text: TextId::new("amazing-grace").unwrap(),
            tune: TuneId::new("azmon").unwrap(),
            arrangement: ArrangementId::new("azmon-satb").unwrap(),
            policy: PairingPolicy::Force {
                reason: "long custom".to_owned(),
            },
        };
        let yaml = pairing_to_string(&original).unwrap();
        assert_eq!(pairing_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn hymnal_plan_round_trips() {
        use crate::hymnal::{HymnalPlan, NumberingPlan, SectionPlan, XrefPolicy};
        use crate::hymn::HymnId;
        let plan = HymnalPlan {
            title: "Seed Booklet".to_owned(),
            sections: vec![SectionPlan {
                name: "Hymns".to_owned(),
                hymns: vec![
                    HymnId::new("amazing-grace-azmon").unwrap(),
                    HymnId::new("while-shepherds-winchester").unwrap(),
                ],
            }],
            numbering: NumberingPlan::SectionBlocks {
                starts: vec![1, 100],
            },
            cross_reference: XrefPolicy::CrossReference,
        };
        let yaml = hymnal_plan_to_string(&plan).unwrap();
        assert_eq!(hymnal_plan_from_str(&yaml).unwrap(), plan);
    }

    // --- Phase 1b: unknown-field rejection + x- escape ---

    #[test]
    fn unknown_field_is_rejected_with_a_location() {
        // A typo `incipt:` (should be `incipit:`) must fail, with a location.
        let yaml = "id: x\nincipt: oops\nlanguage: en\nmeter: CM\nstanzas: []\nrights: { public-domain: pre-1928 }\n";
        let err = text_from_str(yaml).unwrap_err();
        assert!(
            err.location().is_some(),
            "expected a location, got: {err}"
        );
    }

    #[test]
    fn x_prefixed_extension_fields_are_ignored() {
        // The same document but with an `x-note` extension parses fine.
        let original = texts::amazing_grace();
        let mut yaml = text_to_string(&original).unwrap();
        yaml.push_str("x-note: authored by hand for the test\n");
        assert_eq!(text_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn unknown_field_alongside_extension_still_rejected() {
        // An `x-` key present must not mask a real typo elsewhere.
        let mut yaml = text_to_string(&texts::amazing_grace()).unwrap();
        yaml.push_str("x-ok: fine\nbogus-field: nope\n");
        assert!(text_from_str(&yaml).is_err());
    }

    // --- Phase 2b: property round trip over generated aggregates ---

    use proptest::prelude::*;

    fn arb_tune() -> impl Strategy<Value = crate::tune::Tune> {
        use crate::tune::TuneName;
        use crate::tune::duration::Dur;
        use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
        use crate::tune::pitch::{Pitch, Step};

        let arb_event = (0i8..7, -2i8..=2, 2i8..=6, 1u32..=16, any::<bool>(), 0u8..3).prop_map(
            |(step, alter, octave, denom, tie, slur)| Event::Note {
                pitch: Pitch {
                    step: Step::from_index(step),
                    alter,
                    octave,
                },
                dur: Dur::new(1, denom).unwrap(),
                tie,
                slur: match slur {
                    0 => SlurFlag::None,
                    1 => SlurFlag::Start,
                    _ => SlurFlag::Continue,
                },
                fermata: false,
            },
        );
        let arb_phrase = proptest::collection::vec(arb_event, 1..6).prop_map(Phrase::new);
        proptest::collection::vec(arb_phrase, 1..4).prop_map(move |phrases| crate::tune::Tune {
            id: crate::tune::TuneId::new("gen-tune").unwrap(),
            name: TuneName::new("GEN"),
            melody: Melody::new(phrases),
            composer: vec![],
            origin: vec![],
            rights: crate::common::Rights::PublicDomain {
                basis: crate::common::PdBasis::PublishedBefore(1900),
            },
        })
    }

    proptest! {
        #[test]
        fn tune_yaml_round_trip_is_identity(tune in arb_tune()) {
            let yaml = tune_to_string(&tune).unwrap();
            let back = tune_from_str(&yaml).unwrap();
            prop_assert_eq!(back, tune);
        }
    }
}
