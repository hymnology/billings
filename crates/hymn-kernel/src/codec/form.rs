//! The **authoring schema structs** and their conversions to/from the domain
//! aggregates. serde derives live here and nowhere else, so the domain types
//! stay free of serialization concerns; the schema can evolve without touching
//! them. Each `*Form` carries its own conversion pair: `to_domain(&self)`
//! (fallible where the schema can hold bad data; a `String` message on failure,
//! which the codec wraps into `CodecError`) and `from_domain(&T)` (total).
//!
//! Keys are kebab-case; scalar grammar (pitches, durations, meters, …) is the
//! `FromStr`/token layer, reused, not re-derived.

use serde::{Deserialize, Serialize};

use crate::common::{Credit, CreditRole, Rights, SourceRef};
use crate::hymn::alignment::LineSplit;
use crate::hymn::{HymnId, PairingPolicy, PairingRecord};
use crate::hymnal::{HymnalPlan, NumberingPlan, SectionPlan, XrefPolicy};
use crate::text::{
    HymnText, Language, Refrain, ScriptureRef, Stanza, TextAttribution, TextId, Topic,
};
use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
use crate::tune::{Arrangement, ArrangementId, Tune, TuneId, TuneName, Voice, Voicing};

use super::tokens::Token;

/// A phrase of events, then a melody of phrases — the authoring shape of a line.
type MelodyForm = Vec<Vec<EventForm>>;

// ---------------------------------------------------------------------------
// Shared value forms: people, rights, sources, scripture.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PersonForm {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    years: Option<String>,
}

impl PersonForm {
    fn to_credit(&self, role: CreditRole) -> Result<Credit, String> {
        Ok(Credit {
            name: self.name.clone(),
            years: self.years.as_deref().map(Token::parse_years).transpose()?,
            role,
        })
    }

    fn from_credit(c: &Credit) -> PersonForm {
        PersonForm {
            name: c.name.clone(),
            years: c.years.map(|y| Token::display_years(&y)),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct RightsForm {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    public_domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copyright: Option<String>,
}

impl RightsForm {
    fn to_domain(&self) -> Result<Rights, String> {
        match (&self.public_domain, &self.copyright) {
            (Some(pd), None) => Ok(Rights::PublicDomain {
                basis: Token::parse_pd_basis(pd)?,
            }),
            (None, Some(holder)) => Ok(Rights::Copyrighted {
                holder: holder.clone(),
            }),
            (None, None) => Err("rights needs 'public-domain' or 'copyright'".to_owned()),
            (Some(_), Some(_)) => {
                Err("rights cannot be both 'public-domain' and 'copyright'".to_owned())
            }
        }
    }

    fn from_domain(r: &Rights) -> RightsForm {
        match r {
            Rights::PublicDomain { basis } => RightsForm {
                public_domain: Some(Token::display_pd_basis(basis)),
                copyright: None,
            },
            Rights::Copyrighted { holder } => RightsForm {
                public_domain: None,
                copyright: Some(holder.clone()),
            },
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SourceForm {
    collection: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    year: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page: Option<String>,
}

impl SourceForm {
    fn to_domain(&self) -> SourceRef {
        SourceRef {
            collection: self.collection.clone(),
            year: self.year,
            page: self.page.clone(),
        }
    }

    fn from_domain(s: &SourceRef) -> SourceForm {
        SourceForm {
            collection: s.collection.clone(),
            year: s.year,
            page: s.page.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ScriptureForm {
    book: String,
    verses: String,
}

// ---------------------------------------------------------------------------
// Attribution (role-grouped in YAML, a flat role-tagged Vec in the kernel).
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct AttributionForm {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    authors: Vec<PersonForm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    translators: Vec<PersonForm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    versifiers: Vec<PersonForm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    composers: Vec<PersonForm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    arrangers: Vec<PersonForm>,
}

impl AttributionForm {
    fn is_empty(&self) -> bool {
        self.authors.is_empty()
            && self.translators.is_empty()
            && self.versifiers.is_empty()
            && self.composers.is_empty()
            && self.arrangers.is_empty()
    }

    fn to_domain(&self) -> Result<TextAttribution, String> {
        let mut credits = Vec::new();
        for (people, role) in [
            (&self.authors, CreditRole::Author),
            (&self.translators, CreditRole::Translator),
            (&self.versifiers, CreditRole::Versifier),
            (&self.composers, CreditRole::Composer),
            (&self.arrangers, CreditRole::Arranger),
        ] {
            for p in people {
                credits.push(p.to_credit(role)?);
            }
        }
        Ok(TextAttribution { credits })
    }

    fn from_domain(a: &TextAttribution) -> AttributionForm {
        let by = |role: CreditRole| -> Vec<PersonForm> {
            a.credits
                .iter()
                .filter(|c| c.role == role)
                .map(PersonForm::from_credit)
                .collect()
        };
        AttributionForm {
            authors: by(CreditRole::Author),
            translators: by(CreditRole::Translator),
            versifiers: by(CreditRole::Versifier),
            composers: by(CreditRole::Composer),
            arrangers: by(CreditRole::Arranger),
        }
    }
}

// ---------------------------------------------------------------------------
// Melody events.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum SlurForm {
    #[default]
    None,
    Start,
    Continue,
}

impl SlurForm {
    /// serde `skip_serializing_if` predicate.
    fn is_none(&self) -> bool {
        *self == SlurForm::None
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct EventForm {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pitch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dur: Option<String>,
    #[serde(default, skip_serializing_if = "EventForm::is_false")]
    tie: bool,
    #[serde(default, skip_serializing_if = "SlurForm::is_none")]
    slur: SlurForm,
    #[serde(default, skip_serializing_if = "EventForm::is_false")]
    fermata: bool,
}

impl EventForm {
    /// serde `skip_serializing_if` predicate.
    fn is_false(b: &bool) -> bool {
        !*b
    }

    fn to_domain(&self) -> Result<Event, String> {
        match (&self.pitch, &self.rest) {
            (Some(pitch), None) => {
                let dur = self.dur.as_deref().ok_or("note needs a 'dur'")?;
                Ok(Event::Note {
                    pitch: Token::parse_pitch(pitch)?,
                    dur: Token::parse_dur(dur)?,
                    tie: self.tie,
                    slur: match self.slur {
                        SlurForm::None => SlurFlag::None,
                        SlurForm::Start => SlurFlag::Start,
                        SlurForm::Continue => SlurFlag::Continue,
                    },
                    fermata: self.fermata,
                })
            }
            (None, Some(rest)) => {
                if self.dur.is_some() || self.tie || self.slur != SlurForm::None || self.fermata {
                    return Err("a rest carries only a duration".to_owned());
                }
                Ok(Event::Rest {
                    dur: Token::parse_dur(rest)?,
                })
            }
            (Some(_), Some(_)) => {
                Err("an event is either a 'pitch' or a 'rest', not both".to_owned())
            }
            (None, None) => Err("an event needs a 'pitch' or a 'rest'".to_owned()),
        }
    }

    fn from_domain(e: &Event) -> EventForm {
        match e {
            Event::Note {
                pitch,
                dur,
                tie,
                slur,
                fermata,
            } => EventForm {
                pitch: Some(Token::display_pitch(pitch)),
                rest: None,
                dur: Some(Token::display_dur(dur)),
                tie: *tie,
                slur: match slur {
                    SlurFlag::None => SlurForm::None,
                    SlurFlag::Start => SlurForm::Start,
                    SlurFlag::Continue => SlurForm::Continue,
                },
                fermata: *fermata,
            },
            Event::Rest { dur } => EventForm {
                rest: Some(Token::display_dur(dur)),
                ..Default::default()
            },
        }
    }

    /// A melody's phrases of event forms, to the domain.
    fn melody_to_domain(phrases: &MelodyForm) -> Result<Melody, String> {
        let mut out = Vec::with_capacity(phrases.len());
        for phrase in phrases {
            let events = phrase
                .iter()
                .map(EventForm::to_domain)
                .collect::<Result<Vec<_>, _>>()?;
            out.push(Phrase::new(events));
        }
        Ok(Melody::new(out))
    }

    /// A domain melody, to phrases of event forms.
    fn melody_from_domain(m: &Melody) -> MelodyForm {
        m.phrases
            .iter()
            .map(|p| p.events.iter().map(EventForm::from_domain).collect())
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Voicing.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct VoicesForm {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    soprano: Option<MelodyForm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alto: Option<MelodyForm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tenor: Option<MelodyForm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bass: Option<MelodyForm>,
}

impl VoicesForm {
    fn to_domain(&self) -> Result<Voicing, String> {
        let mut voicing = Voicing::new();
        for (part, voice) in [
            (&self.soprano, Voice::Soprano),
            (&self.alto, Voice::Alto),
            (&self.tenor, Voice::Tenor),
            (&self.bass, Voice::Bass),
        ] {
            if let Some(phrases) = part {
                voicing = voicing.with(voice, EventForm::melody_to_domain(phrases)?);
            }
        }
        Ok(voicing)
    }

    fn from_domain(v: &Voicing) -> VoicesForm {
        let mut form = VoicesForm::default();
        for (voice, melody) in v.iter() {
            let m = Some(EventForm::melody_from_domain(melody));
            match voice {
                Voice::Soprano => form.soprano = m,
                Voice::Alto => form.alto = m,
                Voice::Tenor => form.tenor = m,
                Voice::Bass => form.bass = m,
            }
        }
        form
    }
}

// ---------------------------------------------------------------------------
// HymnText.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct TextForm {
    id: String,
    incipit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    language: String,
    meter: String,
    stanzas: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refrain: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "AttributionForm::is_empty")]
    attribution: AttributionForm,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    origin: Vec<SourceForm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    topics: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    scripture: Vec<ScriptureForm>,
    rights: RightsForm,
}

impl TextForm {
    pub(crate) fn to_domain(&self) -> Result<HymnText, String> {
        Ok(HymnText {
            id: TextId::new(&self.id).map_err(|e| format!("bad text id '{}': {e:?}", self.id))?,
            incipit: self.incipit.clone(),
            title: self.title.clone(),
            language: Language::new(&self.language),
            meter: self
                .meter
                .parse()
                .map_err(|e| format!("bad meter '{}': {e:?}", self.meter))?,
            stanzas: self
                .stanzas
                .iter()
                .map(|lines| {
                    Ok(Stanza {
                        lines: lines
                            .iter()
                            .map(|l| Token::parse_line(l))
                            .collect::<Result<_, _>>()?,
                    })
                })
                .collect::<Result<_, String>>()?,
            refrain: self
                .refrain
                .as_ref()
                .map(|lines| {
                    Ok::<_, String>(Refrain {
                        lines: lines
                            .iter()
                            .map(|l| Token::parse_line(l))
                            .collect::<Result<_, _>>()?,
                    })
                })
                .transpose()?,
            attribution: self.attribution.to_domain()?,
            origin: self.origin.iter().map(SourceForm::to_domain).collect(),
            topics: self.topics.iter().map(|t| Topic(t.clone())).collect(),
            scripture: self
                .scripture
                .iter()
                .map(|s| ScriptureRef {
                    book: s.book.clone(),
                    verses: s.verses.clone(),
                })
                .collect(),
            rights: self.rights.to_domain()?,
        })
    }

    pub(crate) fn from_domain(t: &HymnText) -> TextForm {
        TextForm {
            id: t.id.to_string(),
            incipit: t.incipit.clone(),
            title: t.title.clone(),
            language: t.language.to_string(),
            meter: t.meter.to_string(),
            stanzas: t
                .stanzas
                .iter()
                .map(|s| s.lines.iter().map(Token::display_line).collect())
                .collect(),
            refrain: t
                .refrain
                .as_ref()
                .map(|r| r.lines.iter().map(Token::display_line).collect()),
            attribution: AttributionForm::from_domain(&t.attribution),
            origin: t.origin.iter().map(SourceForm::from_domain).collect(),
            topics: t.topics.iter().map(|t| t.0.clone()).collect(),
            scripture: t
                .scripture
                .iter()
                .map(|s| ScriptureForm {
                    book: s.book.clone(),
                    verses: s.verses.clone(),
                })
                .collect(),
            rights: RightsForm::from_domain(&t.rights),
        }
    }
}

// ---------------------------------------------------------------------------
// Tune.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct TuneForm {
    id: String,
    name: String,
    melody: MelodyForm,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    composer: Vec<PersonForm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    origin: Vec<SourceForm>,
    rights: RightsForm,
}

impl TuneForm {
    pub(crate) fn to_domain(&self) -> Result<Tune, String> {
        Ok(Tune {
            id: TuneId::new(&self.id).map_err(|e| format!("bad tune id '{}': {e:?}", self.id))?,
            name: TuneName::new(self.name.clone()),
            melody: EventForm::melody_to_domain(&self.melody)?,
            composer: self
                .composer
                .iter()
                .map(|p| p.to_credit(CreditRole::Composer))
                .collect::<Result<_, _>>()?,
            origin: self.origin.iter().map(SourceForm::to_domain).collect(),
            rights: self.rights.to_domain()?,
        })
    }

    pub(crate) fn from_domain(t: &Tune) -> TuneForm {
        TuneForm {
            id: t.id.to_string(),
            name: t.name.to_string(),
            melody: EventForm::melody_from_domain(&t.melody),
            composer: t.composer.iter().map(PersonForm::from_credit).collect(),
            origin: t.origin.iter().map(SourceForm::from_domain).collect(),
            rights: RightsForm::from_domain(&t.rights),
        }
    }
}

// ---------------------------------------------------------------------------
// Arrangement.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct ArrangementForm {
    id: String,
    tune: String,
    key: String,
    time: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pickup: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    double_bars: Vec<usize>,
    voices: VoicesForm,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    arranger: Vec<PersonForm>,
    rights: RightsForm,
}

impl ArrangementForm {
    pub(crate) fn to_domain(&self) -> Result<Arrangement, String> {
        Ok(Arrangement {
            id: ArrangementId::new(&self.id)
                .map_err(|e| format!("bad arrangement id '{}': {e:?}", self.id))?,
            tune: TuneId::new(&self.tune)
                .map_err(|e| format!("bad tune id '{}': {e:?}", self.tune))?,
            key: Token::parse_key(&self.key)?,
            time: Token::parse_time_sig(&self.time)?,
            pickup: self.pickup.as_deref().map(Token::parse_dur).transpose()?,
            voices: self.voices.to_domain()?,
            double_bars: self.double_bars.clone(),
            arranger: self
                .arranger
                .iter()
                .map(|p| p.to_credit(CreditRole::Arranger))
                .collect::<Result<_, _>>()?,
            rights: self.rights.to_domain()?,
        })
    }

    pub(crate) fn from_domain(a: &Arrangement) -> ArrangementForm {
        ArrangementForm {
            id: a.id.to_string(),
            tune: a.tune.to_string(),
            key: Token::display_key(&a.key),
            time: Token::display_time_sig(&a.time),
            pickup: a.pickup.as_ref().map(Token::display_dur),
            double_bars: a.double_bars.clone(),
            voices: VoicesForm::from_domain(&a.voices),
            arranger: a.arranger.iter().map(PersonForm::from_credit).collect(),
            rights: RightsForm::from_domain(&a.rights),
        }
    }
}

// ---------------------------------------------------------------------------
// Pairing record.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
enum PolicyForm {
    #[default]
    Strict,
    Force {
        reason: String,
    },
}

/// One authored line split. `stanza` and `line` count from 1, as a hymnal
/// prints verse numbers; the domain counts from 0.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct SplitForm {
    stanza: usize,
    line: usize,
    notes: Vec<u16>,
}

impl SplitForm {
    fn to_domain(&self) -> Result<LineSplit, String> {
        if self.stanza == 0 || self.line == 0 {
            return Err(format!(
                "split stanza {} line {}: stanza and line count from 1",
                self.stanza, self.line
            ));
        }
        Ok(LineSplit {
            stanza: self.stanza - 1,
            line: self.line - 1,
            notes: self.notes.clone(),
        })
    }

    fn from_domain(sp: &LineSplit) -> SplitForm {
        SplitForm {
            stanza: sp.stanza + 1,
            line: sp.line + 1,
            notes: sp.notes.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct PairingForm {
    id: String,
    text: String,
    tune: String,
    arrangement: String,
    #[serde(default)]
    policy: PolicyForm,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    splits: Vec<SplitForm>,
}

impl PairingForm {
    pub(crate) fn to_domain(&self) -> Result<PairingRecord, String> {
        Ok(PairingRecord {
            id: HymnId::new(&self.id).map_err(|e| format!("bad hymn id '{}': {e:?}", self.id))?,
            text: TextId::new(&self.text)
                .map_err(|e| format!("bad text id '{}': {e:?}", self.text))?,
            tune: TuneId::new(&self.tune)
                .map_err(|e| format!("bad tune id '{}': {e:?}", self.tune))?,
            arrangement: ArrangementId::new(&self.arrangement)
                .map_err(|e| format!("bad arrangement id '{}': {e:?}", self.arrangement))?,
            policy: match &self.policy {
                PolicyForm::Strict => PairingPolicy::Strict,
                PolicyForm::Force { reason } => PairingPolicy::Force {
                    reason: reason.clone(),
                },
            },
            splits: self
                .splits
                .iter()
                .map(SplitForm::to_domain)
                .collect::<Result<_, _>>()?,
        })
    }

    pub(crate) fn from_domain(p: &PairingRecord) -> PairingForm {
        PairingForm {
            id: p.id.to_string(),
            text: p.text.to_string(),
            tune: p.tune.to_string(),
            arrangement: p.arrangement.to_string(),
            policy: match &p.policy {
                PairingPolicy::Strict => PolicyForm::Strict,
                PairingPolicy::Force { reason } => PolicyForm::Force {
                    reason: reason.clone(),
                },
            },
            splits: p.splits.iter().map(SplitForm::from_domain).collect(),
        }
    }
}

// ---------------------------------------------------------------------------
// Hymnal plan (EPIC-09).
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum NumberingForm {
    Sequential(u16),
    SectionBlocks(Vec<u16>),
    PreserveSource,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
enum XrefForm {
    #[default]
    Omit,
    CrossReference,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionForm {
    name: String,
    hymns: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct HymnalPlanForm {
    title: String,
    sections: Vec<SectionForm>,
    numbering: NumberingForm,
    #[serde(default)]
    cross_reference: XrefForm,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    print_melodic_index: bool,
}

impl HymnalPlanForm {
    pub(crate) fn to_domain(&self) -> Result<HymnalPlan, String> {
        let mut sections = Vec::with_capacity(self.sections.len());
        for s in &self.sections {
            let mut hymns = Vec::with_capacity(s.hymns.len());
            for h in &s.hymns {
                hymns.push(HymnId::new(h).map_err(|e| format!("bad hymn id '{h}': {e:?}"))?);
            }
            sections.push(SectionPlan {
                name: s.name.clone(),
                hymns,
            });
        }
        Ok(HymnalPlan {
            title: self.title.clone(),
            sections,
            numbering: match &self.numbering {
                NumberingForm::Sequential(n) => NumberingPlan::Sequential { start: *n },
                NumberingForm::SectionBlocks(v) => {
                    NumberingPlan::SectionBlocks { starts: v.clone() }
                }
                NumberingForm::PreserveSource => NumberingPlan::PreserveSource,
            },
            cross_reference: match self.cross_reference {
                XrefForm::Omit => XrefPolicy::Omit,
                XrefForm::CrossReference => XrefPolicy::CrossReference,
            },
            print_melodic_index: self.print_melodic_index,
        })
    }

    pub(crate) fn from_domain(p: &HymnalPlan) -> HymnalPlanForm {
        HymnalPlanForm {
            title: p.title.clone(),
            sections: p
                .sections
                .iter()
                .map(|s| SectionForm {
                    name: s.name.clone(),
                    hymns: s.hymns.iter().map(ToString::to_string).collect(),
                })
                .collect(),
            numbering: match &p.numbering {
                NumberingPlan::Sequential { start } => NumberingForm::Sequential(*start),
                NumberingPlan::SectionBlocks { starts } => {
                    NumberingForm::SectionBlocks(starts.clone())
                }
                NumberingPlan::PreserveSource => NumberingForm::PreserveSource,
            },
            cross_reference: match p.cross_reference {
                XrefPolicy::Omit => XrefForm::Omit,
                XrefPolicy::CrossReference => XrefForm::CrossReference,
            },
            print_melodic_index: p.print_melodic_index,
        }
    }
}
