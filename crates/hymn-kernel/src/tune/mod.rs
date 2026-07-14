//! # `tune` — the music side of hymnody (EPIC-02)
//!
//! A [`Tune`] is a named melodic identity (NICAEA, WINCHESTER OLD); an
//! `Arrangement` is one harmonized setting of it. Aggregates reference each
//! other by id, never by value, so each is independently loadable.

use core::fmt;
use core::str::FromStr;

use crate::common::{Slug, SlugError};

pub mod duration;
pub mod pitch;

/// A validated slug identifying a [`Tune`], e.g. `winchester-old`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TuneId(Slug);

/// A validated slug identifying an arrangement, e.g. `winchester-old-satb`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ArrangementId(Slug);

macro_rules! slug_newtype {
    ($ty:ident) => {
        impl $ty {
            /// Validate `s` as a slug and construct.
            pub fn new(s: &str) -> Result<Self, SlugError> {
                Ok($ty(Slug::new(s)?))
            }
            /// The slug as a string slice.
            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }
        }
        impl FromStr for $ty {
            type Err = SlugError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.0.as_str())
            }
        }
    };
}
slug_newtype!(TuneId);
slug_newtype!(ArrangementId);

/// A tune's traditional name, displayed in small caps by convention
/// (NICAEA, WINCHESTER OLD). A free string; the uppercase convention is not
/// enforced here.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TuneName(String);

impl TuneName {
    /// Wrap a name string.
    pub fn new(name: impl Into<String>) -> Self {
        TuneName(name.into())
    }
    /// The name as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TuneName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tune_id_wraps_slug_grammar() {
        assert_eq!(
            TuneId::new("winchester-old").unwrap().as_str(),
            "winchester-old"
        );
        assert_eq!(TuneId::new("NICAEA"), Err(SlugError::LeadingChar('N')));
    }

    #[test]
    fn tune_name_displays_verbatim() {
        assert_eq!(TuneName::new("WINCHESTER OLD").as_str(), "WINCHESTER OLD");
        assert_eq!(TuneName::new("NICAEA").to_string(), "NICAEA");
    }
}
