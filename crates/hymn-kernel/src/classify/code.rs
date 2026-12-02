//! **The compound code** — one human-speakable, round-trippable string per
//! hymn: the texture pair (the socket) and the identity triple (the occupants).
//! A hymnal index, a database row, a URL, and a scholar can all use it.

use core::fmt;
use core::str::FromStr;

use crate::hymn::Hymn;
use crate::text::meter::Meter;

use super::identity::{Contour, DegreeIncipit, TextKey};
use super::texture::{TextTexture, TuneTexture};

/// The **socket**: the two textures, which together decide swappability.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HymnClass {
    /// The text's swappability class.
    pub text_texture: TextTexture,
    /// The tune's swappability class.
    pub tune_texture: TuneTexture,
}

impl fmt::Display for HymnClass {
    /// e.g. `CM ⋈ 8.6.8.6`, or `CM+7.7 ⋈ 8.6.8.6.7.7` when the text has a refrain.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.text_texture.meter())?;
        if let Some(refrain) = self.text_texture.refrain() {
            write!(f, "+{}", HymnClass::join_dotted(refrain))?;
        }
        write!(
            f,
            " ⋈ {}",
            HymnClass::join_dotted(self.tune_texture.capacity())
        )
    }
}

impl FromStr for HymnClass {
    type Err = ClassCodeError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (left, right) = s
            .split_once(" ⋈ ")
            .ok_or(ClassCodeError("missing ' ⋈ ' separator"))?;
        let (meter_str, refrain) = match left.split_once('+') {
            Some((m, r)) => (m, Some(HymnClass::parse_dotted(r)?)),
            None => (left, None),
        };
        let meter: Meter = meter_str.parse().map_err(|_| ClassCodeError("meter"))?;
        Ok(HymnClass {
            text_texture: TextTexture::from_parts(meter, refrain),
            tune_texture: TuneTexture::from_capacity(HymnClass::parse_dotted(right)?),
        })
    }
}

/// The **occupants**: the content-derived identity codes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HymnIdentity {
    /// The folded text key.
    pub text: TextKey,
    /// The tune's degree incipit.
    pub tune: DegreeIncipit,
    /// The tune's Parsons contour.
    pub contour: Contour,
}

impl fmt::Display for HymnIdentity {
    /// e.g. `t:en/amazing-grace-how-sweet-the-sound m:5U-3U-2U-1U-... c:*ddd...`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "t:{}/{} m:{} c:{}",
            self.text.language,
            self.text.url_safe(),
            self.tune,
            self.contour
        )
    }
}

impl FromStr for HymnIdentity {
    type Err = ClassCodeError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut text = None;
        let mut incipit = None;
        let mut contour = None;
        for field in s.split_whitespace() {
            let (tag, value) = field
                .split_once(':')
                .ok_or(ClassCodeError("field missing ':'"))?;
            match tag {
                "t" => {
                    let (lang, folded) = value
                        .split_once('/')
                        .ok_or(ClassCodeError("t: missing '/'"))?;
                    text = Some(TextKey {
                        language: crate::text::Language::new(lang),
                        folded: folded.replace('-', " "),
                    });
                }
                "m" => incipit = Some(value.parse().map_err(|_| ClassCodeError("incipit"))?),
                "c" => contour = Some(value.parse().map_err(|_| ClassCodeError("contour"))?),
                _ => return Err(ClassCodeError("unknown field tag")),
            }
        }
        Ok(HymnIdentity {
            text: text.ok_or(ClassCodeError("missing t:"))?,
            tune: incipit.ok_or(ClassCodeError("missing m:"))?,
            contour: contour.ok_or(ClassCodeError("missing c:"))?,
        })
    }
}

impl Hymn {
    /// The hymn's **class** — the texture socket. `None` when the text is
    /// irregular (no mechanical swappability class).
    pub fn class(&self) -> Option<HymnClass> {
        Some(HymnClass {
            text_texture: TextTexture::of(self.text())?,
            tune_texture: TuneTexture::of(self.tune()),
        })
    }

    /// The hymn's **identity** — the content-derived codes of its occupants.
    pub fn identity(&self) -> HymnIdentity {
        HymnIdentity {
            text: TextKey::of(self.text()),
            tune: DegreeIncipit::of(&self.tune().melody),
            contour: Contour::of(&self.tune().melody),
        }
    }
}

/// Why a compound-code string failed to parse.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ClassCodeError(pub &'static str);

impl fmt::Display for ClassCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid hymn code: {}", self.0)
    }
}

impl core::error::Error for ClassCodeError {}

impl HymnClass {
    fn join_dotted(counts: &[u8]) -> String {
        counts
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }

    fn parse_dotted(s: &str) -> Result<Vec<u8>, ClassCodeError> {
        s.split('.')
            .map(|p| p.parse::<u8>().map_err(|_| ClassCodeError("dotted count")))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hymn::{HymnId, PairingPolicy};
    use crate::text::HymnText;
    use crate::tune::Arrangement;
    use crate::tune::Tune;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn amazing_grace_hymn() -> Hymn {
            Hymn::pair(
                HymnId::new("amazing-grace-azmon").unwrap(),
                HymnText::amazing_grace(),
                Tune::azmon(),
                Arrangement::azmon_satb(),
                PairingPolicy::Strict,
            )
            .unwrap()
        }
    }

    #[test]
    fn class_is_the_texture_pair_and_round_trips() {
        let class = Fixture::amazing_grace_hymn().class().unwrap();
        assert_eq!(class.to_string(), "CM ⋈ 8.6.8.6");
        assert_eq!(class.to_string().parse::<HymnClass>().unwrap(), class);
    }

    #[test]
    fn class_with_refrain_round_trips() {
        // Synthesize a refrain texture and check the +refrain grammar survives.
        let class = HymnClass {
            text_texture: TextTexture::from_parts("CM".parse().unwrap(), Some(vec![7, 7])),
            tune_texture: TuneTexture::from_capacity(vec![8, 6, 8, 6, 7, 7]),
        };
        assert_eq!(class.to_string(), "CM+7.7 ⋈ 8.6.8.6.7.7");
        assert_eq!(class.to_string().parse::<HymnClass>().unwrap(), class);
    }

    #[test]
    fn identity_round_trips_and_carries_the_text_key() {
        let identity = Fixture::amazing_grace_hymn().identity();
        assert!(
            identity
                .to_string()
                .starts_with("t:en/amazing-grace-how-sweet-the-sound m:")
        );
        assert_eq!(
            identity.to_string().parse::<HymnIdentity>().unwrap(),
            identity
        );
    }

    #[test]
    fn swappable_texts_share_class_and_tune_codes_but_differ_in_text_key() {
        // AZMON + Amazing Grace vs AZMON + While Shepherds: same socket, same
        // tune identity, different text key — dedup sees one tune, two texts.
        let ag = Fixture::amazing_grace_hymn();
        let ws = Hymn::pair(
            HymnId::new("while-shepherds-azmon").unwrap(),
            HymnText::while_shepherds_watched(),
            Tune::azmon(),
            Arrangement::azmon_satb(),
            PairingPolicy::Strict,
        )
        .unwrap();

        assert_eq!(ag.class(), ws.class(), "same texture socket");
        let (ia, iw) = (ag.identity(), ws.identity());
        assert_eq!(ia.tune, iw.tune, "same tune incipit");
        assert_eq!(ia.contour, iw.contour, "same tune contour");
        assert_ne!(ia.text, iw.text, "different text key");
    }
}
