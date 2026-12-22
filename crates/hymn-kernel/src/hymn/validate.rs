//! The total audit function over a whole [`Hymn`]: it re-runs the
//! component checks (text scan, arrangement well-formedness) *in context* and
//! adds the cross-cutting ones only the triple can see — alignment, forced
//! pairings surfaced for review, and rights coherence. Corpus CI (EPIC-07)
//! runs this on every hymn. Never panics.

use crate::common::Rights;
use crate::text::scan::ScanViolation;
use crate::tune::ArrangementViolation;

use super::alignment::{AlignError, Alignment};
use super::{Hymn, PairingPolicy};

/// One way a hymn is not well-formed. Component violations are re-surfaced;
/// the last three are cross-cutting concerns unique to the triple.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Violation {
    /// The text fails to scan against its declared meter (EPIC-01).
    Text(ScanViolation),
    /// The arrangement's voices disagree (EPIC-02).
    Arrangement(ArrangementViolation),
    /// A stanza cannot be aligned to the tune.
    Alignment {
        /// Zero-based stanza index.
        stanza: usize,
        /// Why it failed.
        detail: AlignError,
    },
    /// The pairing was forced past the compatibility gate; the reason is
    /// surfaced, never hidden.
    ForcedPairing {
        /// The recorded justification.
        reason: String,
    },
    /// The components' rights states are mixed (some public-domain, some
    /// copyrighted) — surfaced for a human to reconcile (e.g. a public-domain
    /// text and tune under a copyrighted arrangement).
    RightsIncoherent,
}

impl Hymn {
    fn is_public_domain(rights: &Rights) -> bool {
        matches!(rights, Rights::PublicDomain { .. })
    }

    /// Whether the triple's rights states are uniform (all public-domain or all
    /// copyrighted). A mix is flagged for review.
    fn rights_coherent(&self) -> bool {
        let parts = [
            &self.text().rights,
            &self.tune().rights,
            &self.arrangement().rights,
        ];
        let any_pd = parts.iter().any(|r| Self::is_public_domain(r));
        let any_copyright = parts.iter().any(|r| !Self::is_public_domain(r));
        !(any_pd && any_copyright)
    }

    /// Audit `hymn`, returning every violation found. An empty vec means the hymn
    /// is well-formed on every axis. Total and pure.
    pub fn validate(&self) -> Vec<Violation> {
        let mut out = Vec::new();

        out.extend(self.text().scan().into_iter().map(Violation::Text));
        out.extend(
            self.arrangement()
                .check()
                .into_iter()
                .map(Violation::Arrangement),
        );

        if let Err((stanza, detail)) =
            Alignment::of_with_splits(self.text(), &self.tune().melody, self.splits())
        {
            out.push(Violation::Alignment { stanza, detail });
        }

        if let PairingPolicy::Force { reason } = self.policy() {
            out.push(Violation::ForcedPairing {
                reason: reason.clone(),
            });
        }

        if !self.rights_coherent() {
            out.push(Violation::RightsIncoherent);
        }

        out
    }
}
