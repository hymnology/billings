//! The **authoring schema structs** and their conversions to/from the domain
//! aggregates. serde derives live here and nowhere else, so the domain types
//! stay free of serialization concerns; the schema can evolve without touching
//! them. Every conversion is total and returns a `String` message on failure
//! (the codec wraps it into `CodecError`).
//!
//! Keys are kebab-case; scalar grammar (pitches, durations, meters, …) is the
//! `FromStr`/token layer, reused, not re-derived.

use serde::{Deserialize, Serialize};

use crate::common::{Credit, CreditRole, PdBasis, Rights, SourceRef, YearRange};
use crate::hymn::{HymnId, PairingPolicy, PairingRecord};
use crate::hymnal::{HymnalPlan, NumberingPlan, SectionPlan, XrefPolicy};
use crate::text::{
    HymnText, Language, Line, Refrain, ScriptureRef, Stanza, Syllable, TextAttribution, TextId,
    Topic,
};
use crate::tune::melody::{Event, Melody, Phrase, SlurFlag};
use crate::tune::{Arrangement, ArrangementId, Tune, TuneId, TuneName, Voice, Voicing};

use super::tokens::{
    display_dur, display_key, display_pitch, display_time_sig, parse_dur, parse_key, parse_pitch,
    parse_time_sig,
};

/// A phrase of events, then a melody of phrases — the authoring shape of a line.
type MelodyForm = Vec<Vec<EventForm>>;

// ---------------------------------------------------------------------------
// Shared value forms: years, people, rights, sources, scripture.
// ---------------------------------------------------------------------------

fn parse_years(s: &str) -> Result<YearRange, String> {
    let s = s.trim();
    if let Some(start) = s.strip_suffix('-') {
        return Ok(YearRange {
            start: start
                .trim()
                .parse()
                .map_err(|_| format!("bad year in '{s}'"))?,
            end: None,
        });
    }
    match s.split_once('-') {
        Some((a, b)) => Ok(YearRange {
            start: a.trim().parse().map_err(|_| format!("bad year in '{s}'"))?,
            end: Some(b.trim().parse().map_err(|_| format!("bad year in '{s}'"))?),
        }),
        None => Ok(YearRange {
            start: s.parse().map_err(|_| format!("bad year in '{s}'"))?,
            end: None,
        }),
    }
}

fn display_years(y: &YearRange) -> String {
    match y.end {
        Some(end) => format!("{}-{}", y.start, end),
        None => format!("{}-", y.start),
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PersonForm {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    years: Option<String>,
}

fn person_to_credit(p: &PersonForm, role: CreditRole) -> Result<Credit, String> {
    Ok(Credit {
        name: p.name.clone(),
        years: p.years.as_deref().map(parse_years).transpose()?,
        role,
    })
}

fn credit_to_person(c: &Credit) -> PersonForm {
    PersonForm {
        name: c.name.clone(),
        years: c.years.map(|y| display_years(&y)),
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

fn parse_pd_basis(v: &str) -> Result<PdBasis, String> {
    let v = v.trim();
    if let Some(year) = v.strip_prefix("pre-") {
        Ok(PdBasis::PublishedBefore(
            year.trim()
                .parse()
                .map_err(|_| format!("bad year in 'pre-{year}'"))?,
        ))
    } else if v.eq_ignore_ascii_case("dedicated") {
        Ok(PdBasis::Dedicated)
    } else {
        Ok(PdBasis::Other(v.to_owned()))
    }
}

fn pd_basis_to_string(b: &PdBasis) -> String {
    match b {
        PdBasis::PublishedBefore(year) => format!("pre-{year}"),
        PdBasis::Dedicated => "dedicated".to_owned(),
        PdBasis::Other(reason) => reason.clone(),
    }
}

fn rights_from_form(f: &RightsForm) -> Result<Rights, String> {
    match (&f.public_domain, &f.copyright) {
        (Some(pd), None) => Ok(Rights::PublicDomain {
            basis: parse_pd_basis(pd)?,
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

fn rights_to_form(r: &Rights) -> RightsForm {
    match r {
        Rights::PublicDomain { basis } => RightsForm {
            public_domain: Some(pd_basis_to_string(basis)),
            copyright: None,
        },
        Rights::Copyrighted { holder } => RightsForm {
            public_domain: None,
            copyright: Some(holder.clone()),
        },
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

fn source_from_form(f: &SourceForm) -> SourceRef {
    SourceRef {
        collection: f.collection.clone(),
        year: f.year,
        page: f.page.clone(),
    }
}

fn source_to_form(s: &SourceRef) -> SourceForm {
    SourceForm {
        collection: s.collection.clone(),
        year: s.year,
        page: s.page.clone(),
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
}

fn attribution_from_form(f: &AttributionForm) -> Result<TextAttribution, String> {
    let mut credits = Vec::new();
    for (people, role) in [
        (&f.authors, CreditRole::Author),
        (&f.translators, CreditRole::Translator),
        (&f.versifiers, CreditRole::Versifier),
        (&f.composers, CreditRole::Composer),
        (&f.arrangers, CreditRole::Arranger),
    ] {
        for p in people {
            credits.push(person_to_credit(p, role)?);
        }
    }
    Ok(TextAttribution { credits })
}

fn attribution_to_form(a: &TextAttribution) -> AttributionForm {
    let by = |role: CreditRole| -> Vec<PersonForm> {
        a.credits
            .iter()
            .filter(|c| c.role == role)
            .map(credit_to_person)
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

// ---------------------------------------------------------------------------
// Lines: one string per line, `-` marks syllable breaks, spaces mark words.
// ---------------------------------------------------------------------------

fn line_from_string(s: &str) -> Line {
    let mut syllables = Vec::new();
    for word in s.split_whitespace() {
        let mut parts = word.split('-');
        if let Some(first) = parts.next() {
            syllables.push(Syllable::word(first));
        }
        for part in parts {
            syllables.push(Syllable::cont(part));
        }
    }
    Line { syllables }
}

fn line_to_string(line: &Line) -> String {
    let mut s = String::new();
    for syllable in &line.syllables {
        if syllable.starts_word {
            if !s.is_empty() {
                s.push(' ');
            }
        } else {
            s.push('-');
        }
        s.push_str(&syllable.text);
    }
    s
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

fn is_false(b: &bool) -> bool {
    !*b
}
fn slur_is_none(s: &SlurForm) -> bool {
    *s == SlurForm::None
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
    #[serde(default, skip_serializing_if = "is_false")]
    tie: bool,
    #[serde(default, skip_serializing_if = "slur_is_none")]
    slur: SlurForm,
    #[serde(default, skip_serializing_if = "is_false")]
    fermata: bool,
}

fn event_from_form(f: &EventForm) -> Result<Event, String> {
    match (&f.pitch, &f.rest) {
        (Some(pitch), None) => {
            let dur = f.dur.as_deref().ok_or("note needs a 'dur'")?;
            Ok(Event::Note {
                pitch: parse_pitch(pitch)?,
                dur: parse_dur(dur)?,
                tie: f.tie,
                slur: match f.slur {
                    SlurForm::None => SlurFlag::None,
                    SlurForm::Start => SlurFlag::Start,
                    SlurForm::Continue => SlurFlag::Continue,
                },
                fermata: f.fermata,
            })
        }
        (None, Some(rest)) => {
            if f.dur.is_some() || f.tie || f.slur != SlurForm::None || f.fermata {
                return Err("a rest carries only a duration".to_owned());
            }
            Ok(Event::Rest {
                dur: parse_dur(rest)?,
            })
        }
        (Some(_), Some(_)) => Err("an event is either a 'pitch' or a 'rest', not both".to_owned()),
        (None, None) => Err("an event needs a 'pitch' or a 'rest'".to_owned()),
    }
}

fn event_to_form(e: &Event) -> EventForm {
    match e {
        Event::Note {
            pitch,
            dur,
            tie,
            slur,
            fermata,
        } => EventForm {
            pitch: Some(display_pitch(pitch)),
            rest: None,
            dur: Some(display_dur(dur)),
            tie: *tie,
            slur: match slur {
                SlurFlag::None => SlurForm::None,
                SlurFlag::Start => SlurForm::Start,
                SlurFlag::Continue => SlurForm::Continue,
            },
            fermata: *fermata,
        },
        Event::Rest { dur } => EventForm {
            rest: Some(display_dur(dur)),
            ..Default::default()
        },
    }
}

fn melody_from_form(phrases: &MelodyForm) -> Result<Melody, String> {
    let mut out = Vec::with_capacity(phrases.len());
    for phrase in phrases {
        let events = phrase
            .iter()
            .map(event_from_form)
            .collect::<Result<Vec<_>, _>>()?;
        out.push(Phrase::new(events));
    }
    Ok(Melody::new(out))
}

fn melody_to_form(m: &Melody) -> MelodyForm {
    m.phrases
        .iter()
        .map(|p| p.events.iter().map(event_to_form).collect())
        .collect()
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

fn voicing_from_form(f: &VoicesForm) -> Result<Voicing, String> {
    let mut voicing = Voicing::new();
    for (part, voice) in [
        (&f.soprano, Voice::Soprano),
        (&f.alto, Voice::Alto),
        (&f.tenor, Voice::Tenor),
        (&f.bass, Voice::Bass),
    ] {
        if let Some(phrases) = part {
            voicing = voicing.with(voice, melody_from_form(phrases)?);
        }
    }
    Ok(voicing)
}

fn voicing_to_form(v: &Voicing) -> VoicesForm {
    let mut form = VoicesForm::default();
    for (voice, melody) in v.iter() {
        let m = Some(melody_to_form(melody));
        match voice {
            Voice::Soprano => form.soprano = m,
            Voice::Alto => form.alto = m,
            Voice::Tenor => form.tenor = m,
            Voice::Bass => form.bass = m,
        }
    }
    form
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

pub(crate) fn text_from_form(f: &TextForm) -> Result<HymnText, String> {
    Ok(HymnText {
        id: TextId::new(&f.id).map_err(|e| format!("bad text id '{}': {e:?}", f.id))?,
        incipit: f.incipit.clone(),
        title: f.title.clone(),
        language: Language::new(&f.language),
        meter: f
            .meter
            .parse()
            .map_err(|e| format!("bad meter '{}': {e:?}", f.meter))?,
        stanzas: f
            .stanzas
            .iter()
            .map(|lines| Stanza {
                lines: lines.iter().map(|l| line_from_string(l)).collect(),
            })
            .collect(),
        refrain: f.refrain.as_ref().map(|lines| Refrain {
            lines: lines.iter().map(|l| line_from_string(l)).collect(),
        }),
        attribution: attribution_from_form(&f.attribution)?,
        origin: f.origin.iter().map(source_from_form).collect(),
        topics: f.topics.iter().map(|t| Topic(t.clone())).collect(),
        scripture: f
            .scripture
            .iter()
            .map(|s| ScriptureRef {
                book: s.book.clone(),
                verses: s.verses.clone(),
            })
            .collect(),
        rights: rights_from_form(&f.rights)?,
    })
}

pub(crate) fn text_to_form(t: &HymnText) -> TextForm {
    TextForm {
        id: t.id.to_string(),
        incipit: t.incipit.clone(),
        title: t.title.clone(),
        language: t.language.to_string(),
        meter: t.meter.to_string(),
        stanzas: t
            .stanzas
            .iter()
            .map(|s| s.lines.iter().map(line_to_string).collect())
            .collect(),
        refrain: t
            .refrain
            .as_ref()
            .map(|r| r.lines.iter().map(line_to_string).collect()),
        attribution: attribution_to_form(&t.attribution),
        origin: t.origin.iter().map(source_to_form).collect(),
        topics: t.topics.iter().map(|t| t.0.clone()).collect(),
        scripture: t
            .scripture
            .iter()
            .map(|s| ScriptureForm {
                book: s.book.clone(),
                verses: s.verses.clone(),
            })
            .collect(),
        rights: rights_to_form(&t.rights),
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

pub(crate) fn tune_from_form(f: &TuneForm) -> Result<Tune, String> {
    Ok(Tune {
        id: TuneId::new(&f.id).map_err(|e| format!("bad tune id '{}': {e:?}", f.id))?,
        name: TuneName::new(f.name.clone()),
        melody: melody_from_form(&f.melody)?,
        composer: f
            .composer
            .iter()
            .map(|p| person_to_credit(p, CreditRole::Composer))
            .collect::<Result<_, _>>()?,
        origin: f.origin.iter().map(source_from_form).collect(),
        rights: rights_from_form(&f.rights)?,
    })
}

pub(crate) fn tune_to_form(t: &Tune) -> TuneForm {
    TuneForm {
        id: t.id.to_string(),
        name: t.name.to_string(),
        melody: melody_to_form(&t.melody),
        composer: t.composer.iter().map(credit_to_person).collect(),
        origin: t.origin.iter().map(source_to_form).collect(),
        rights: rights_to_form(&t.rights),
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
    voices: VoicesForm,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    arranger: Vec<PersonForm>,
    rights: RightsForm,
}

pub(crate) fn arrangement_from_form(f: &ArrangementForm) -> Result<Arrangement, String> {
    Ok(Arrangement {
        id: ArrangementId::new(&f.id)
            .map_err(|e| format!("bad arrangement id '{}': {e:?}", f.id))?,
        tune: TuneId::new(&f.tune).map_err(|e| format!("bad tune id '{}': {e:?}", f.tune))?,
        key: parse_key(&f.key)?,
        time: parse_time_sig(&f.time)?,
        voices: voicing_from_form(&f.voices)?,
        arranger: f
            .arranger
            .iter()
            .map(|p| person_to_credit(p, CreditRole::Arranger))
            .collect::<Result<_, _>>()?,
        rights: rights_from_form(&f.rights)?,
    })
}

pub(crate) fn arrangement_to_form(a: &Arrangement) -> ArrangementForm {
    ArrangementForm {
        id: a.id.to_string(),
        tune: a.tune.to_string(),
        key: display_key(&a.key),
        time: display_time_sig(&a.time),
        voices: voicing_to_form(&a.voices),
        arranger: a.arranger.iter().map(credit_to_person).collect(),
        rights: rights_to_form(&a.rights),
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct PairingForm {
    id: String,
    text: String,
    tune: String,
    arrangement: String,
    #[serde(default)]
    policy: PolicyForm,
}

pub(crate) fn pairing_from_form(f: &PairingForm) -> Result<PairingRecord, String> {
    Ok(PairingRecord {
        id: HymnId::new(&f.id).map_err(|e| format!("bad hymn id '{}': {e:?}", f.id))?,
        text: TextId::new(&f.text).map_err(|e| format!("bad text id '{}': {e:?}", f.text))?,
        tune: TuneId::new(&f.tune).map_err(|e| format!("bad tune id '{}': {e:?}", f.tune))?,
        arrangement: ArrangementId::new(&f.arrangement)
            .map_err(|e| format!("bad arrangement id '{}': {e:?}", f.arrangement))?,
        policy: match &f.policy {
            PolicyForm::Strict => PairingPolicy::Strict,
            PolicyForm::Force { reason } => PairingPolicy::Force {
                reason: reason.clone(),
            },
        },
    })
}

pub(crate) fn pairing_to_form(p: &PairingRecord) -> PairingForm {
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
}

pub(crate) fn hymnal_plan_from_form(f: &HymnalPlanForm) -> Result<HymnalPlan, String> {
    let mut sections = Vec::with_capacity(f.sections.len());
    for s in &f.sections {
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
        title: f.title.clone(),
        sections,
        numbering: match &f.numbering {
            NumberingForm::Sequential(n) => NumberingPlan::Sequential { start: *n },
            NumberingForm::SectionBlocks(v) => NumberingPlan::SectionBlocks { starts: v.clone() },
            NumberingForm::PreserveSource => NumberingPlan::PreserveSource,
        },
        cross_reference: match f.cross_reference {
            XrefForm::Omit => XrefPolicy::Omit,
            XrefForm::CrossReference => XrefPolicy::CrossReference,
        },
    })
}

pub(crate) fn hymnal_plan_to_form(p: &HymnalPlan) -> HymnalPlanForm {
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
            NumberingPlan::SectionBlocks { starts } => NumberingForm::SectionBlocks(starts.clone()),
            NumberingPlan::PreserveSource => NumberingForm::PreserveSource,
        },
        cross_reference: match p.cross_reference {
            XrefPolicy::Omit => XrefForm::Omit,
            XrefPolicy::CrossReference => XrefForm::CrossReference,
        },
    }
}
