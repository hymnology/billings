//! **Texture** — the swappability class, the primary object of this EPIC.
//!
//! A [`TextTexture`] is what any compatible tune must offer; a [`TuneTexture`]
//! is what a tune offers a text. The load-bearing invariant is that
//! [`TextTexture::fits`] agrees with EPIC-03's Strict `pair()` — and it stays honest because
//! `fits` **delegates to the same rule table** (`hymn::compat::meter_fit`)
//! rather than re-deriving it. Forking that logic is the named failure mode the
//! equivalence theorem test guards against.

use crate::hymn::compat::MeterFit;
use crate::text::HymnText;
use crate::text::meter::Meter;
use crate::tune::Tune;

/// The swappability class of a text: its canonical (alias-blind) meter plus any
/// refrain line-count shape. Two texts with equal `TextTexture` fit exactly the
/// same tunes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TextTexture {
    meter: Meter,
    refrain: Option<Vec<u8>>,
}

impl TextTexture {
    /// Derive a text's texture. `None` for an irregular meter — an irregular
    /// text has no mechanical swappability class (it pairs only by `Force`).
    pub fn of(text: &HymnText) -> Option<TextTexture> {
        if matches!(text.meter, Meter::Irregular) {
            return None;
        }
        let refrain = text.refrain_counts();
        Some(TextTexture {
            meter: text.meter.clone(),
            refrain: (!refrain.is_empty()).then_some(refrain),
        })
    }

    /// Construct directly from parts (used by the code parser).
    pub fn from_parts(meter: Meter, refrain: Option<Vec<u8>>) -> TextTexture {
        TextTexture { meter, refrain }
    }

    /// The canonical meter.
    pub fn meter(&self) -> &Meter {
        &self.meter
    }

    /// The refrain line-count shape, if the text has a refrain.
    pub fn refrain(&self) -> Option<&[u8]> {
        self.refrain.as_deref()
    }
}

/// How a tune repeats within a stanza. v1 models only a single pass; `Twice`
/// (tune sung twice per stanza, modeled explicitly) is reserved for v2.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum RepeatScheme {
    /// Sung once per stanza.
    #[default]
    Once,
}

/// The swappability class of a tune: its per-phrase lyric capacity plus refrain
/// capacity and repeat scheme. Derived from the melody, never authored.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TuneTexture {
    capacity: Vec<u8>,
    refrain_capacity: Option<Vec<u8>>,
    repeat: RepeatScheme,
}

impl TuneTexture {
    /// Derive a tune's texture from its canonical melody.
    pub fn of(tune: &Tune) -> TuneTexture {
        TuneTexture {
            capacity: tune.lyric_capacity(),
            refrain_capacity: None,
            repeat: RepeatScheme::Once,
        }
    }

    /// Construct from a bare capacity vector (v1 defaults: no refrain, sung
    /// once) — used by the code parser.
    pub fn from_capacity(capacity: Vec<u8>) -> TuneTexture {
        TuneTexture {
            capacity,
            refrain_capacity: None,
            repeat: RepeatScheme::Once,
        }
    }

    /// The per-phrase lyric capacity.
    pub fn capacity(&self) -> &[u8] {
        &self.capacity
    }

    /// The refrain capacity, if the tune carries a refrain.
    pub fn refrain_capacity(&self) -> Option<&[u8]> {
        self.refrain_capacity.as_deref()
    }

    /// The repeat scheme.
    pub fn repeat(&self) -> RepeatScheme {
        self.repeat
    }
}

impl TextTexture {
    /// **The invariant of this EPIC**: `Self::fits(TextTexture::of(t), TuneTexture::of(u))`
    /// equals `pair(t, u, arr, Strict).is_ok()` for all well-scanning values.
    ///
    /// Implemented by calling EPIC-03's `meter_fit` — one source of truth. The
    /// classified outcome (`Exact` vs `TuneDoubled`) is available via
    /// [`TextTexture::fit_kind`]; `fits` collapses it to a yes/no.
    pub fn fits(&self, tune: &TuneTexture) -> bool {
        self.fit_kind(tune).is_some()
    }

    /// The kind of fit, or `None` when the two textures are incompatible.
    pub fn fit_kind(&self, tune: &TuneTexture) -> Option<MeterFit> {
        self.meter
            .fit(self.refrain.as_deref().unwrap_or(&[]), &tune.capacity)
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hymn::{Hymn, HymnId, PairingPolicy};
    use crate::tune::Arrangement;

    /// Shared builders for these tests.
    struct Fixture;

    impl Fixture {
        fn arb_meter() -> impl Strategy<Value = Meter> {
            (proptest::collection::vec(1u8..=20, 1..=6), any::<bool>()).prop_map(
                |(lines, doubled)| {
                    let mut s = lines
                        .iter()
                        .map(u8::to_string)
                        .collect::<Vec<_>>()
                        .join(".");
                    if doubled {
                        s.push_str(".D");
                    }
                    s.parse().unwrap()
                },
            )
        }
    }

    // --- Phase 1a: the texture layer reproduces EPIC-03's pairing results ---

    #[test]
    fn texture_fit_matches_pair_over_the_fixture_matrix() {
        type TextF = (&'static str, fn() -> crate::text::HymnText);
        type TuneF = (
            &'static str,
            fn() -> crate::tune::Tune,
            fn() -> crate::tune::Arrangement,
        );
        let text_fixtures: [TextF; 2] = [
            ("amazing-grace", HymnText::amazing_grace),
            ("while-shepherds", HymnText::while_shepherds_watched),
        ];
        let tune_fixtures: [TuneF; 2] = [
            ("azmon", Tune::azmon, Arrangement::azmon_satb),
            (
                "winchester-old",
                Tune::winchester_old,
                Arrangement::winchester_old_unison,
            ),
        ];

        for (t_slug, text_fn) in text_fixtures {
            for (u_slug, tune_fn, arr_fn) in tune_fixtures {
                let text = text_fn();
                let tune = tune_fn();
                let texture_fits =
                    TextTexture::fits(&TextTexture::of(&text).unwrap(), &TuneTexture::of(&tune));
                let pair_ok = Hymn::pair(
                    HymnId::new(&format!("{t_slug}-{u_slug}")).unwrap(),
                    text,
                    tune,
                    arr_fn(),
                    PairingPolicy::Strict,
                )
                .is_ok();
                assert_eq!(
                    texture_fits, pair_ok,
                    "texture-fit must equal pair() for {t_slug} x {u_slug}"
                );
            }
        }
    }

    #[test]
    fn irregular_text_has_no_texture() {
        let mut text = HymnText::amazing_grace();
        text.meter = Meter::Irregular;
        assert!(TextTexture::of(&text).is_none());
    }

    #[test]
    fn two_cm_texts_share_a_texture() {
        // The swappability point: two different CM texts have equal TextTexture,
        // so they are interchangeable over any tune either one fits.
        let a = TextTexture::of(&HymnText::amazing_grace()).unwrap();
        let b = TextTexture::of(&HymnText::while_shepherds_watched()).unwrap();
        assert_eq!(a, b);
    }

    // --- Phase 1b: the equivalence theorem, and the v2 boundary ---

    use proptest::prelude::*;

    proptest! {
        #[test]
        fn texture_fit_iff_meter_fit(
            meter in Fixture::arb_meter(),
            refrain in proptest::collection::vec(1u8..=20, 0..=3),
            capacity in proptest::collection::vec(1u8..=20, 1..=8),
        ) {
            // `fits` must be exactly the rule table's verdict — no fork.
            let refrain_opt = (!refrain.is_empty()).then(|| refrain.clone());
            let tt = TextTexture { meter: meter.clone(), refrain: refrain_opt };
            let tu = TuneTexture::from_capacity(capacity.clone());
            let via_texture = tt.fits(&tu);
            let via_rule = meter.fit(&refrain, &capacity).is_ok();
            prop_assert_eq!(via_texture, via_rule);
        }
    }

    #[test]
    #[ignore = "v2: stress/accent skeleton unmodeled — iambic and trochaic CM share a texture"]
    fn stress_mismatch_is_a_known_v2_gap() {
        // "Amazing Grace" (iambic CM) and a trochaic CM text currently classify
        // identically, so v1 would call them swappable. When v2 adds a stress
        // skeleton to TextTexture, these must differ. Until then this documents
        // the counterexample and fails on purpose (hence #[ignore]).
        let iambic = TextTexture::of(&HymnText::amazing_grace()).unwrap();
        let trochaic = TextTexture::of(&HymnText::while_shepherds_watched()).unwrap();
        assert_ne!(
            iambic, trochaic,
            "v2 must distinguish metrical stress; v1 does not"
        );
    }
}
