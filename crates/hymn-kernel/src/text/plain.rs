//! A hymn's words as a plain-text page: title, credits, numbered stanzas, the
//! refrain after stanza 1, and the sources.

use crate::common::{Credit, CreditRole, SourceRef};

use super::{HymnText, Line};

impl HymnText {
    /// Lay the words out for reading, with syllable breaks joined. The refrain
    /// prints once, after stanza 1. Ends with a newline.
    pub fn plain_text(&self) -> String {
        let title = self.title.as_ref().unwrap_or(&self.incipit);
        let mut head = title.to_uppercase();
        let credits: Vec<String> = self.attribution.credits.iter().map(Self::credit).collect();
        if !credits.is_empty() {
            head.push('\n');
            head.push_str(&credits.join(", "));
        }

        let mut blocks = vec![head];
        for (i, stanza) in self.stanzas.iter().enumerate() {
            let number = format!("{}.", i + 1);
            blocks.push(Self::block(&format!("{number:<4}"), "    ", &stanza.lines));
            if let (0, Some(refrain)) = (i, &self.refrain) {
                let lines = Self::block("      ", "      ", &refrain.lines);
                blocks.push(format!("    Refrain:\n{lines}"));
            }
        }
        if !self.origin.is_empty() {
            let sources: Vec<String> = self.origin.iter().map(Self::source).collect();
            blocks.push(sources.join("\n"));
        }
        blocks.join("\n\n") + "\n"
    }

    /// The lines, one per row: `first` before the first, `rest` before the others.
    fn block(first: &str, rest: &str, lines: &[Line]) -> String {
        lines
            .iter()
            .enumerate()
            .map(|(i, line)| format!("{}{}", if i == 0 { first } else { rest }, line.text()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// An author by name alone; anyone else with what they did.
    fn credit(credit: &Credit) -> String {
        match credit.role {
            CreditRole::Author => credit.to_string(),
            CreditRole::Translator => format!("tr. {credit}"),
            role => format!("{role} {credit}"),
        }
    }

    /// The collection, then its year and page when known.
    fn source(source: &SourceRef) -> String {
        let mut out = source.collection.clone();
        if let Some(year) = source.year {
            out.push_str(&format!(", {year}"));
        }
        if let Some(page) = &source.page {
            out.push_str(&format!(", {page}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::YearRange;
    use crate::text::Refrain;

    #[test]
    fn text_plain_hymn_text_plain_text_lays_out_one_stanza() {
        assert_eq!(
            HymnText::amazing_grace().plain_text(),
            "AMAZING GRACE\n\
             John Newton (1725\u{2013}1807)\n\
             \n\
             1.  Amazing grace how sweet the sound\n\
             \x20   That saved a wretch like me\n\
             \x20   I once was lost but now am found\n\
             \x20   Was blind but now I see\n\
             \n\
             Olney Hymns, 1779\n"
        );
    }

    #[test]
    fn text_plain_hymn_text_plain_text_prints_the_refrain_once_after_stanza_one() {
        let mut text = HymnText::amazing_grace();
        text.stanzas = vec![text.stanzas[0].clone(); 10];
        text.refrain = Some(Refrain {
            lines: text.stanzas[0].lines[..2].to_vec(),
        });
        let page = text.plain_text();
        assert!(
            page.contains(
                "    Was blind but now I see\n\
                 \n\
                 \x20   Refrain:\n\
                 \x20     Amazing grace how sweet the sound\n\
                 \x20     That saved a wretch like me\n\
                 \n\
                 2.  Amazing"
            ),
            "{page}"
        );
        assert_eq!(page.matches("Refrain:").count(), 1);
        assert!(page.contains("\n10. Amazing"), "{page}");
    }

    #[test]
    fn text_plain_hymn_text_plain_text_uses_the_incipit_without_a_title() {
        let page = HymnText::while_shepherds_watched().plain_text();
        assert!(
            page.starts_with("WHILE SHEPHERDS WATCHED THEIR FLOCKS BY NIGHT\n"),
            "{page}"
        );
    }

    #[test]
    fn text_plain_hymn_text_plain_text_names_translators_and_pages() {
        let mut text = HymnText::amazing_grace();
        text.attribution.credits.push(Credit {
            name: "Jane Doe".to_owned(),
            years: Some(YearRange {
                start: 1800,
                end: None,
            }),
            role: CreditRole::Translator,
        });
        text.origin[0].year = None;
        text.origin[0].page = Some("p. 12".to_owned());
        let page = text.plain_text();
        assert!(
            page.contains("\nJohn Newton (1725\u{2013}1807), tr. Jane Doe (1800\u{2013})\n"),
            "{page}"
        );
        assert!(page.ends_with("\n\nOlney Hymns, p. 12\n"), "{page}");
    }

    #[test]
    fn text_plain_hymn_text_plain_text_omits_missing_credits_and_sources() {
        let mut text = HymnText::amazing_grace();
        text.attribution.credits.clear();
        text.origin.clear();
        let page = text.plain_text();
        assert!(page.starts_with("AMAZING GRACE\n\n1.  "), "{page}");
        assert!(page.ends_with("Was blind but now I see\n"), "{page}");
    }
}
