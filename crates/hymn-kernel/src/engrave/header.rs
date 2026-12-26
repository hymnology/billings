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

        // A composer who arranged their own tune is named once.
        let (composers, arrangers) = (&hymn.tune().composer, &hymn.arrangement().arranger);
        let is_same = composers
            .iter()
            .map(|c| &c.name)
            .eq(arrangers.iter().map(|a| &a.name));
        let arranger = Self::join_credits(arrangers.iter());
        if !arranger.is_empty() && !is_same {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::CreditRole;
    use crate::hymn::{HymnId, PairingPolicy};
    use crate::text::HymnText;
    use crate::tune::{Arrangement, Tune};

    struct Fixture;

    impl Fixture {
        /// The header of Amazing Grace to AZMON, arranged by these people.
        fn header(arrangers: Vec<Credit>) -> String {
            let mut arrangement = Arrangement::azmon_satb();
            arrangement.arranger = arrangers;
            let hymn = Hymn::pair(
                HymnId::new("amazing-grace-azmon").unwrap(),
                HymnText::amazing_grace(),
                Tune::azmon(),
                arrangement,
                PairingPolicy::Strict,
            );
            Lily::header(&hymn.unwrap(), &EngraveOptions::default())
        }

        /// The composer of AZMON, credited as its arranger.
        fn composer_as_arranger() -> Credit {
            let mut credit = Tune::azmon().composer[0].clone();
            credit.role = CreditRole::Arranger;
            credit
        }
    }

    #[test]
    fn engrave_header_lily_header_names_a_composer_who_arranged_once() {
        let mut credit = Fixture::composer_as_arranger();
        for years in [credit.years, None] {
            credit.years = years;
            let header = Fixture::header(vec![credit.clone()]);
            assert!(header.contains("composer = "), "{header}");
            assert!(!header.contains("arranger"), "{header}");
        }
    }

    #[test]
    fn engrave_header_lily_header_keeps_an_arranger_who_worked_with_the_composer() {
        let mut other = Fixture::composer_as_arranger();
        other.name = "Lowell Mason".to_owned();
        let header = Fixture::header(vec![Fixture::composer_as_arranger(), other]);
        assert!(header.contains("arranger = \"arr. "), "{header}");
    }
}
