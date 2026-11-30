//! Cross-domain vocabulary shared by every kernel module: validated slugs and
//! the provenance types (credits, sources, rights) that texts and tunes share.

use core::fmt;
use core::str::FromStr;

/// A human-meaningful, validated slug identifier, e.g. `winchester-old`.
///
/// The grammar is deliberately narrow so ids are stable, URL-safe, and
/// unambiguous across the corpus:
///
/// - non-empty,
/// - only lowercase ASCII letters, ASCII digits, and `-`,
/// - must begin with a lowercase letter (so no leading digit and no leading `-`),
/// - must not end with `-`, and no two `-` in a row.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Slug(String);

/// Why a candidate string is not a valid [`Slug`].
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum SlugError {
    /// The slug was empty.
    Empty,
    /// The first character was not a lowercase ASCII letter.
    LeadingChar(char),
    /// The slug ended with `-`.
    TrailingHyphen,
    /// Two `-` appeared in a row.
    DoubleHyphen,
    /// A character outside `[a-z0-9-]` appeared.
    InvalidChar(char),
}

impl fmt::Display for SlugError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SlugError::Empty => f.write_str("slug is empty"),
            SlugError::LeadingChar(c) => {
                write!(f, "slug must begin with a lowercase letter, found {c:?}")
            }
            SlugError::TrailingHyphen => f.write_str("slug must not end with '-'"),
            SlugError::DoubleHyphen => f.write_str("slug must not contain '--'"),
            SlugError::InvalidChar(c) => write!(f, "slug contains invalid character {c:?}"),
        }
    }
}

impl core::error::Error for SlugError {}

impl Slug {
    /// Validate `s` as a slug and construct a [`Slug`].
    pub fn new(s: &str) -> Result<Self, SlugError> {
        let mut chars = s.chars();
        match chars.next() {
            None => return Err(SlugError::Empty),
            Some(first) if !first.is_ascii_lowercase() => {
                return Err(SlugError::LeadingChar(first));
            }
            Some(_) => {}
        }

        let mut prev_hyphen = false;
        for c in chars {
            match c {
                'a'..='z' | '0'..='9' => prev_hyphen = false,
                '-' if prev_hyphen => return Err(SlugError::DoubleHyphen),
                '-' => prev_hyphen = true,
                other => return Err(SlugError::InvalidChar(other)),
            }
        }
        if prev_hyphen {
            return Err(SlugError::TrailingHyphen);
        }

        Ok(Slug(s.to_owned()))
    }

    /// The slug as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Slug {
    type Err = SlugError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl fmt::Display for Slug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A span of years for a person (birth–death) or a work. `end` open when a
/// person is living or the end is unknown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct YearRange {
    /// The opening year (e.g. birth). Negative for BCE.
    pub start: i16,
    /// The closing year (e.g. death), if known.
    pub end: Option<i16>,
}

impl fmt::Display for YearRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.end {
            Some(end) => write!(f, "{}\u{2013}{}", self.start, end),
            None => write!(f, "{}\u{2013}", self.start),
        }
    }
}

/// The role a person played in bringing a work into being.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CreditRole {
    /// Wrote the original text.
    Author,
    /// Rendered the text into another language.
    Translator,
    /// Cast prose (often scripture) into metrical verse.
    Versifier,
    /// Composed the music.
    Composer,
    /// Harmonized or set an existing tune.
    Arranger,
}

impl fmt::Display for CreditRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CreditRole::Author => "author",
            CreditRole::Translator => "translator",
            CreditRole::Versifier => "versifier",
            CreditRole::Composer => "composer",
            CreditRole::Arranger => "arranger",
        })
    }
}

/// One attributed person, with an optional lifespan and their role.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Credit {
    /// The person's name as it appears in the corpus.
    pub name: String,
    /// Their lifespan, when known.
    pub years: Option<YearRange>,
    /// What they contributed.
    pub role: CreditRole,
}

impl fmt::Display for Credit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.years {
            Some(years) => write!(f, "{} ({})", self.name, years),
            None => f.write_str(&self.name),
        }
    }
}

/// Why a work is in the public domain.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PdBasis {
    /// First published before the given year (behind the corpus wall).
    PublishedBefore(i16),
    /// Explicitly dedicated to the public domain by the rights holder.
    Dedicated,
    /// Some other stated basis.
    Other(String),
}

impl fmt::Display for PdBasis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PdBasis::PublishedBefore(year) => write!(f, "published before {year}"),
            PdBasis::Dedicated => f.write_str("dedicated to the public domain"),
            PdBasis::Other(reason) => f.write_str(reason),
        }
    }
}

/// The rights state of a work: public domain (with a basis) or copyrighted.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Rights {
    /// In the public domain, for a stated reason.
    PublicDomain {
        /// Why it is public domain.
        basis: PdBasis,
    },
    /// Under copyright, held by someone.
    Copyrighted {
        /// The rights holder.
        holder: String,
    },
}

impl fmt::Display for Rights {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rights::PublicDomain { basis } => write!(f, "Public Domain ({basis})"),
            Rights::Copyrighted { holder } => write!(f, "\u{00a9} {holder}"),
        }
    }
}

/// Where a work was found: a collection, an optional year, an optional locator.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SourceRef {
    /// The hymnal or collection name.
    pub collection: String,
    /// Publication year, if known.
    pub year: Option<i16>,
    /// A page number or entry locator within the collection.
    pub page: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_kebab_slug_and_rejects_edges() {
        assert_eq!(
            Slug::new("winchester-old").unwrap().as_str(),
            "winchester-old"
        );
        assert_eq!(Slug::new(""), Err(SlugError::Empty));
        assert_eq!(Slug::new("1st"), Err(SlugError::LeadingChar('1')));
        assert_eq!(Slug::new("a--b"), Err(SlugError::DoubleHyphen));
        assert_eq!(Slug::new("nope-"), Err(SlugError::TrailingHyphen));
        assert_eq!(
            Slug::new("caf\u{e9}"),
            Err(SlugError::InvalidChar('\u{e9}'))
        );
    }

    #[test]
    fn slug_error_displays_and_is_std_error() {
        // Display renders a human message...
        assert_eq!(SlugError::Empty.to_string(), "slug is empty");
        assert_eq!(
            SlugError::InvalidChar('_').to_string(),
            "slug contains invalid character '_'"
        );
        // ...and it composes as a std::error::Error (usable with `?` / Box<dyn Error>).
        fn use_it() -> Result<(), Box<dyn core::error::Error>> {
            Slug::new("Bad")?;
            Ok(())
        }
        assert!(use_it().is_err());
    }
}
