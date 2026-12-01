//! The `\header { }` block — the domain's attribution metadata made visible on
//! every page: title, poet (authors + translators), composer, arranger, and
//! the tune-name/meter caption hymnals print in the corner.

use crate::common::Credit;
use crate::hymn::Hymn;

use super::Lily;
use super::{CaptionStyle, EngraveOptions};

impl Lily {
    fn join_credits<'a>(credits: impl Iterator<Item = &'a Credit>) -> String {
        credits
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Build the `\header` block for a hymn. Empty fields are omitted; the default
    /// LilyPond footer is suppressed with `tagline = ##f`.
    pub(crate) fn header(hymn: &Hymn, opts: &EngraveOptions) -> String {
        let text = hymn.text();
        let mut fields: Vec<(&str, String)> = Vec::new();

        let title = text.title.clone().unwrap_or_else(|| text.incipit.clone());
        fields.push(("title", title));

        let poet = Self::join_credits(
            text.attribution
                .authors()
                .chain(text.attribution.translators()),
        );
        if !poet.is_empty() {
            fields.push(("poet", poet));
        }

        let composer = Self::join_credits(hymn.tune().composer.iter());
        if !composer.is_empty() {
            fields.push(("composer", composer));
        }

        let arranger = Self::join_credits(hymn.arrangement().arranger.iter());
        if !arranger.is_empty() {
            fields.push(("arranger", format!("arr. {arranger}")));
        }

        if let CaptionStyle::TuneAndMeter = opts.caption {
            fields.push(("meter", format!("{}  {}", hymn.tune().name, text.meter)));
        }

        let mut out = String::from("\\header {\n");
        for (key, value) in fields {
            out.push_str(&format!("  {key} = {}\n", Self::quoted(&value)));
        }
        out.push_str("  tagline = ##f\n}\n");
        out
    }
}
