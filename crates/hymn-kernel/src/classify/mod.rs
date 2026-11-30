//! # `classify` — classification & identity (EPIC-12)
//!
//! Three layers of classification, all **pure derivation** from EPIC-01/02/03
//! values (no new dependencies):
//!
//! 1. **Texture** ([`texture`]) — the swappability class. `TextTexture` and
//!    `TuneTexture` with a `fits` relation that is the quotient of EPIC-03's
//!    Strict compatibility (proven equal, not asserted).
//! 2. **Identity** ([`identity`]) — content-derived codes that recognize a
//!    melody or text regardless of name or key: an HTI-style `DegreeIncipit`,
//!    a Parsons `Contour`, and a normalized `TextKey`.
//! 3. **Compound** ([`code`]) — one human-speakable code per hymn, and
//!    [`matching`] — the ingestion dedup hook.

pub mod code;
pub mod identity;
pub mod matching;
pub mod texture;
