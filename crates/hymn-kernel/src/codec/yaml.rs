//! The [`Yaml`] codec namespace — `<aggregate>_{from_str,to_string}` pairs — plus
//! the `x-` extension handling. Each takes/returns plain strings and a
//! [`CodecError`]; no path, no format-crate type crosses the
//! boundary.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_yaml_ng::{Mapping, Value};

use crate::common::PdBasis;
use crate::hymn::PairingRecord;
use crate::hymnal::HymnalPlan;
use crate::text::HymnText;
use crate::tune::{Arrangement, Tune};

use super::CodecError;
use super::form;
use super::tokens::Token;

/// Namespace for the YAML document codec: one `<aggregate>_from_str` /
/// `<aggregate>_to_string` pair per aggregate.
///
/// Zero-sized. YAML is one authoring format among possible others, so these
/// are not `FromStr`/`Display` impls on the domain types.
pub struct Yaml;

impl Yaml {
    /// Whether any mapping key anywhere in the document is an `x-` extension key.
    fn has_extension_keys(v: &Value) -> bool {
        match v {
            Value::Mapping(m) => m.iter().any(|(k, val)| {
                k.as_str().is_some_and(|s| s.starts_with("x-")) || Self::has_extension_keys(val)
            }),
            Value::Sequence(s) => s.iter().any(Self::has_extension_keys),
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
                    out.insert(k, Self::strip_extension_keys(val));
                }
                Value::Mapping(out)
            }
            Value::Sequence(s) => {
                Value::Sequence(s.into_iter().map(Self::strip_extension_keys).collect())
            }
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
                if !Self::has_extension_keys(&value) {
                    // A genuine typo/unknown field — return the located error.
                    return Err(first.into());
                }
                let cleaned = serde_yaml_ng::to_string(&Self::strip_extension_keys(value))?;
                serde_yaml_ng::from_str::<F>(&cleaned).map_err(Into::into)
            }
        }
    }

    fn emit<T: Serialize>(value: &T) -> Result<String, CodecError> {
        serde_yaml_ng::to_string(value).map_err(Into::into)
    }

    /// Parse a public-domain basis as the corpus files write it: `pre-1931`,
    /// `dedicated`, or a stated reason.
    pub fn pd_basis_from_str(s: &str) -> Result<PdBasis, CodecError> {
        Token::parse_pd_basis(s).map_err(CodecError::message)
    }

    /// Parse a `HymnText` from its YAML form.
    pub fn text_from_str(s: &str) -> Result<HymnText, CodecError> {
        Self::parse_form::<form::TextForm>(s)?
            .to_domain()
            .map_err(CodecError::message)
    }

    /// Emit a `HymnText` as YAML.
    pub fn text_to_string(t: &HymnText) -> Result<String, CodecError> {
        Self::emit(&form::TextForm::from_domain(t))
    }

    /// Parse a `Tune` from its YAML form.
    pub fn tune_from_str(s: &str) -> Result<Tune, CodecError> {
        Self::parse_form::<form::TuneForm>(s)?
            .to_domain()
            .map_err(CodecError::message)
    }

    /// Emit a `Tune` as YAML.
    pub fn tune_to_string(t: &Tune) -> Result<String, CodecError> {
        Self::emit(&form::TuneForm::from_domain(t))
    }

    /// Parse an `Arrangement` from its YAML form.
    pub fn arrangement_from_str(s: &str) -> Result<Arrangement, CodecError> {
        Self::parse_form::<form::ArrangementForm>(s)?
            .to_domain()
            .map_err(CodecError::message)
    }

    /// Emit an `Arrangement` as YAML.
    pub fn arrangement_to_string(a: &Arrangement) -> Result<String, CodecError> {
        Self::emit(&form::ArrangementForm::from_domain(a))
    }

    /// Parse a `PairingRecord` from its YAML form.
    pub fn pairing_from_str(s: &str) -> Result<PairingRecord, CodecError> {
        Self::parse_form::<form::PairingForm>(s)?
            .to_domain()
            .map_err(CodecError::message)
    }

    /// Emit a `PairingRecord` as YAML.
    pub fn pairing_to_string(p: &PairingRecord) -> Result<String, CodecError> {
        Self::emit(&form::PairingForm::from_domain(p))
    }

    /// Parse a `HymnalPlan` from its YAML form.
    pub fn hymnal_plan_from_str(s: &str) -> Result<HymnalPlan, CodecError> {
        Self::parse_form::<form::HymnalPlanForm>(s)?
            .to_domain()
            .map_err(CodecError::message)
    }

    /// Emit a `HymnalPlan` as YAML.
    pub fn hymnal_plan_to_string(p: &HymnalPlan) -> Result<String, CodecError> {
        Self::emit(&form::HymnalPlanForm::from_domain(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- Phase 2a: semantic-identity round trips, all four aggregates ---

    #[test]
    fn text_round_trips() {
        let original = HymnText::amazing_grace();
        let yaml = Yaml::text_to_string(&original).unwrap();
        assert_eq!(Yaml::text_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn text_with_refrain_and_no_title_round_trips() {
        let original = HymnText::while_shepherds_watched();
        let yaml = Yaml::text_to_string(&original).unwrap();
        assert_eq!(Yaml::text_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn codec_yaml_pd_basis_reads_the_corpus_token() {
        assert_eq!(
            Yaml::pd_basis_from_str("pre-1931").unwrap(),
            PdBasis::PublishedBefore(1931)
        );
        assert!(Yaml::pd_basis_from_str("pre-war").is_err());
    }

    #[test]
    fn tune_round_trips() {
        let original = Tune::azmon();
        let yaml = Yaml::tune_to_string(&original).unwrap();
        assert_eq!(Yaml::tune_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn arrangement_round_trips() {
        let original = Arrangement::azmon_satb();
        let yaml = Yaml::arrangement_to_string(&original).unwrap();
        assert_eq!(Yaml::arrangement_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn codec_yaml_arrangement_pickup_round_trips() {
        let original = Arrangement {
            pickup: Some(crate::tune::duration::Dur::quarter()),
            ..Arrangement::azmon_satb()
        };
        let yaml = Yaml::arrangement_to_string(&original).unwrap();
        assert!(yaml.contains("time: 4/4\npickup: '4'\n"), "got: {yaml}");
        assert_eq!(Yaml::arrangement_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn codec_yaml_arrangement_double_bars_round_trip() {
        let original = Arrangement {
            double_bars: vec![2, 3],
            ..Arrangement::azmon_satb()
        };
        let yaml = Yaml::arrangement_to_string(&original).unwrap();
        assert!(
            yaml.contains("time: 4/4\ndouble-bars:\n- 2\n- 3\n"),
            "{yaml}"
        );
        assert_eq!(Yaml::arrangement_from_str(&yaml).unwrap(), original);
        let without = Yaml::arrangement_to_string(&Arrangement::azmon_satb()).unwrap();
        assert!(!without.contains("double-bars"), "{without}");
    }

    #[test]
    fn codec_yaml_arrangement_without_pickup_does_not_emit_the_key() {
        let yaml = Yaml::arrangement_to_string(&Arrangement::azmon_satb()).unwrap();
        assert!(!yaml.contains("pickup"), "got: {yaml}");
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
            splits: vec![crate::hymn::alignment::LineSplit {
                stanza: 2,
                line: 0,
                notes: vec![1, 2, 1],
            }],
        };
        let yaml = Yaml::pairing_to_string(&original).unwrap();
        assert!(yaml.contains("stanza: 3"), "splits count from 1: {yaml}");
        assert_eq!(Yaml::pairing_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn codec_yaml_pairing_from_str_rejects_zero_based_split() {
        let yaml = "id: a-b\ntext: a\ntune: b\narrangement: b-satb\nsplits:\n- stanza: 0\n  line: 1\n  notes: [1]\n";
        assert!(Yaml::pairing_from_str(yaml).is_err());
    }

    #[test]
    fn hymnal_plan_round_trips() {
        use crate::hymn::HymnId;
        use crate::hymnal::{HymnalPlan, NumberingPlan, SectionPlan, XrefPolicy};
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
            print_melodic_index: false,
        };
        let yaml = Yaml::hymnal_plan_to_string(&plan).unwrap();
        assert_eq!(Yaml::hymnal_plan_from_str(&yaml).unwrap(), plan);
    }

    #[test]
    fn codec_yaml_hymnal_plan_print_melodic_index_round_trips() {
        let yaml = "title: T\nsections:\n- name: All\n  hymns:\n  - a\nnumbering: !sequential 1\ncross-reference: omit\nprint-melodic-index: true\n";
        let plan = Yaml::hymnal_plan_from_str(yaml).unwrap();
        assert!(plan.print_melodic_index);
        let out = Yaml::hymnal_plan_to_string(&plan).unwrap();
        assert!(out.contains("print-melodic-index: true"), "got: {out}");
        assert_eq!(Yaml::hymnal_plan_from_str(&out).unwrap(), plan);
    }

    #[test]
    fn codec_yaml_hymnal_plan_without_print_melodic_index_defaults_off() {
        let yaml = include_str!("../../../../corpus/hymnals/seed-booklet.yaml");
        let plan = Yaml::hymnal_plan_from_str(yaml).unwrap();
        assert!(!plan.print_melodic_index);
        let out = Yaml::hymnal_plan_to_string(&plan).unwrap();
        assert!(!out.contains("print-melodic-index"), "got: {out}");
    }

    // --- Phase 1b: unknown-field rejection + x- escape ---

    #[test]
    fn unknown_field_is_rejected_with_a_location() {
        // A typo `incipt:` (should be `incipit:`) must fail, with a location.
        let yaml = "id: x\nincipt: oops\nlanguage: en\nmeter: CM\nstanzas: []\nrights: { public-domain: pre-1928 }\n";
        let err = Yaml::text_from_str(yaml).unwrap_err();
        assert!(err.location().is_some(), "expected a location, got: {err}");
    }

    #[test]
    fn x_prefixed_extension_fields_are_ignored() {
        // The same document but with an `x-note` extension parses fine.
        let original = HymnText::amazing_grace();
        let mut yaml = Yaml::text_to_string(&original).unwrap();
        yaml.push_str("x-note: authored by hand for the test\n");
        assert_eq!(Yaml::text_from_str(&yaml).unwrap(), original);
    }

    #[test]
    fn unknown_field_alongside_extension_still_rejected() {
        // An `x-` key present must not mask a real typo elsewhere.
        let mut yaml = Yaml::text_to_string(&HymnText::amazing_grace()).unwrap();
        yaml.push_str("x-ok: fine\nbogus-field: nope\n");
        assert!(Yaml::text_from_str(&yaml).is_err());
    }

    // --- Phase 2b: property round trip over generated aggregates ---

    use proptest::prelude::*;

    /// Proptest generators for this module.
    struct Gen;

    impl Gen {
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
    }

    proptest! {
        #[test]
        fn tune_yaml_round_trip_is_identity(tune in Gen::arb_tune()) {
            let yaml = Yaml::tune_to_string(&tune).unwrap();
            let back = Yaml::tune_from_str(&yaml).unwrap();
            prop_assert_eq!(back, tune);
        }
    }
}
