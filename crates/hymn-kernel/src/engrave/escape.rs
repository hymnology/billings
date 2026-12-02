//! The single chokepoint for turning corpus-sourced strings into LilyPond
//! tokens. Every author name, title, and lyric syllable passes through here, so
//! a hostile character can never break the emitted source.

use super::Lily;

impl Lily {
    /// A LilyPond quoted string literal: wraps `s` in `"…"`, escaping `"` and `\`.
    /// Used for header fields and any text that may contain spaces or punctuation.
    pub(crate) fn quoted(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                _ => out.push(c),
            }
        }
        out.push('"');
        out
    }

    /// A single lyric syllable token. Plain alphanumeric syllables are emitted
    /// bare; anything with a space, hyphen, digit-adjacent punctuation, `#`, `"`,
    /// `\`, or other markup-significant character is quoted so `\lyricmode` cannot
    /// misread it.
    pub(crate) fn lyric_syllable(s: &str) -> String {
        let safe_bare = !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphabetic() || c == '\'' || c == '\u{2019}');
        if safe_bare {
            s.to_owned()
        } else {
            Self::quoted(s)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_and_backslashes_are_escaped() {
        assert_eq!(Lily::quoted(r#"a "b" \c"#), r#""a \"b\" \\c""#);
    }

    #[test]
    fn hash_and_non_ascii_survive_inside_quotes() {
        assert_eq!(Lily::quoted("C# café"), "\"C# café\"");
    }

    #[test]
    fn plain_syllable_is_bare_but_specials_are_quoted() {
        assert_eq!(Lily::lyric_syllable("maz"), "maz");
        assert_eq!(Lily::lyric_syllable("O'er"), "O'er"); // apostrophe allowed bare
        assert_eq!(Lily::lyric_syllable("grace,"), "\"grace,\"");
        assert_eq!(Lily::lyric_syllable("#"), "\"#\"");
        assert_eq!(Lily::lyric_syllable(""), "\"\"");
    }
}
