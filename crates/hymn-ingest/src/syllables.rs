//! Split English words into syllables.
//!
//! Hymnals print the first verse with its syllables marked and the others
//! without. A program can only guess them: these rules find the right number in
//! about 98 of 100 words of the finished carols. They count what is sung, so a
//! silent `e` makes no syllable.

/// The splitter.
pub struct Syllables;

impl Syllables {
    /// Words that the rules get wrong, and their endings.
    const KNOWN: [&'static str; 78] = [
        "a-gain",
        "a-gainst",
        "al-le-lu-ia",
        "beasts",
        "be-ing",
        "beth-le-hem",
        "cre-ate",
        "cre-a-ted",
        "cre-a-tion",
        "cre-a-tor",
        "di-a-dem",
        "di-et",
        "em-ma-nu-el",
        "eve-ning",
        "ev-ery",
        "eyes",
        "ga-bri-el",
        "gi-ant",
        "hal-le-lu-jah",
        "has-ten",
        "hea-then",
        "heav-en",
        "heav-ens",
        "heav-en-ly",
        "hence-forth",
        "here-in",
        "high-est",
        "in-to",
        "is-ra-el",
        "je-ho-vah",
        "je-ru-sa-lem",
        "li-on",
        "lis-ten",
        "may-be",
        "mes-si-ah",
        "more-o-ver",
        "na-ked",
        "na-za-reth",
        "no-el",
        "noth-ing",
        "now-ell",
        "on-to",
        "o-ri-ent",
        "peo-ple",
        "peo-ples",
        "pi-e-ty",
        "po-em",
        "po-et",
        "pow-er",
        "qui-et",
        "ra-diance",
        "ra-diant",
        "sa-cred",
        "sa-viour",
        "sci-ence",
        "shep-herd",
        "shep-herds",
        "some-thing",
        "some-times",
        "there-fore",
        "there-in",
        "there-of",
        "through-out",
        "tri-umph",
        "tri-umph-ant",
        "un-to",
        "up-on",
        "vi-o-let",
        "wel-come",
        "where-fore",
        "where-in",
        "where-on",
        "wick-ed",
        "wise-men",
        "with-in",
        "with-out",
        "fore-told",
        "fore-tell",
    ];
    /// Consonants that start a syllable together.
    const ONSETS: [&'static str; 35] = [
        "bl", "br", "ch", "cl", "cr", "dr", "fl", "fr", "gl", "gr", "ph", "pl", "pr", "qu", "sc",
        "sh", "sk", "sl", "sm", "sn", "sp", "st", "sw", "th", "tr", "tw", "wh", "wr", "chr", "scr",
        "shr", "spr", "str", "thr", "spl",
    ];

    /// The syllables of a word from under the notes, where `-` marks them. OCR
    /// loses marks, so a word without any is split by rule.
    pub fn sung(word: &str) -> Vec<String> {
        if word.contains('-') {
            let parts = word.split('-').filter(|part| !part.is_empty());
            return parts.map(str::to_owned).collect();
        }
        Self::of(word)
    }

    /// The syllables of a word from a plain verse, where `-` is a part of the
    /// word: `stable-floor` is `sta`, `ble-`, `floor`.
    pub fn printed(word: &str) -> Vec<String> {
        word.split_inclusive('-').flat_map(Self::of).collect()
    }

    /// The syllables of one word, by rule. Signs around the word stay.
    pub fn of(word: &str) -> Vec<String> {
        let word: Vec<char> = word.chars().collect();
        let Some(start) = word.iter().position(|c| c.is_alphabetic()) else {
            return (!word.is_empty())
                .then(|| word.iter().collect())
                .into_iter()
                .collect();
        };
        let end = word
            .iter()
            .rposition(|c| c.is_alphabetic())
            .unwrap_or(start)
            + 1;
        let cuts = Self::cuts(&word[start..end]);
        let mut from = 0;
        let mut parts = Vec::new();
        for cut in cuts.into_iter().map(|cut| start + cut).chain([word.len()]) {
            parts.push(word[from..cut].iter().collect());
            from = cut;
        }
        parts
    }

    /// Before which letters a new syllable starts, the first one left out.
    fn cuts(word: &[char]) -> Vec<usize> {
        let lower: String = word
            .iter()
            .map(|c| match c {
                '’' | '‘' => '\'',
                c => c.to_lowercase().next().unwrap_or(*c),
            })
            .collect();
        let stem = lower.trim_end_matches("'s");
        if let Some(known) = Self::KNOWN.iter().find(|k| k.replace('-', "") == stem) {
            let marks = known.char_indices().filter(|(_, c)| *c == '-');
            return marks
                .zip(0..)
                .map(|((at, _), before)| at - before)
                .collect();
        }
        let letters: Vec<char> = lower.chars().collect();
        let nuclei = Self::nuclei(&letters, stem.chars().count());
        let pairs = nuclei.windows(2);
        pairs
            .map(|pair| Self::cut(&letters, pair[0].1 + 1, pair[1].0))
            .collect()
    }

    /// Where to part the consonants `from..to` between two vowels.
    fn cut(letters: &[char], from: usize, to: usize) -> usize {
        let between: String = letters[from..to].iter().collect();
        let rest: String = letters[to..].iter().collect();
        let doubled = to >= from + 2 && letters[to - 1] == letters[to - 2];
        let is_onset = |n: usize| {
            n <= to - from && {
                let start: String = letters[to - n..to].iter().collect();
                Self::ONSETS.contains(&start.as_str())
            }
        };
        let is_ending = ["ing", "ings", "ing's", "éd", "èd", "eth"].contains(&rest.as_str());
        if (is_ending && !doubled) || between == "ck" {
            return to; // keep-ing, wick-ed
        }
        if rest == "ed" && !doubled && to > from + 1 && !is_onset(2) && letters[to - 1] != 'l' {
            return to; // want-ed
        }
        if to <= from + 1 {
            return from; // Ma-ry
        }
        // lit-tle
        let is_le = letters[to - 1] == 'l' && ["e", "es", "ed", "e's"].contains(&rest.as_str());
        // Chris-tian, whis-per
        if ["st", "sp", "sk"].contains(&between.as_str()) {
            return to - 1;
        }
        if is_onset(3) && to > from + 3 {
            to - 3
        } else if is_onset(2) || is_le {
            to - 2 // chil-dren
        } else {
            to - 1 // won-der
        }
    }

    /// The vowels that carry a syllable each, as first and last letter. `end` is
    /// where the word ends before an `'s`.
    fn nuclei(letters: &[char], end: usize) -> Vec<(usize, usize)> {
        let voiced = Self::voiced(letters, end);
        let mut nuclei: Vec<(usize, usize)> = Vec::new();
        for i in (0..letters.len()).filter(|&i| voiced[i]) {
            match nuclei.last_mut() {
                Some((_, last)) if *last + 1 == i && !Self::parts(letters, *last) => *last = i,
                // o'er
                Some((_, last)) if *last + 2 == i && letters[i - 1] == '\'' => *last = i,
                _ => nuclei.push((i, i)),
            }
        }
        nuclei
    }

    /// Whether the vowels at `at` and after it belong to two syllables.
    fn parts(letters: &[char], at: usize) -> bool {
        let rest: String = letters[at + 1..].iter().collect();
        let before = at.checked_sub(1).map_or(' ', |i| letters[i]);
        match (letters[at], letters[at + 1]) {
            ('y', _) | (_, 'è' | 'é' | 'ë') | ('a', 'e' | 'o') => true,
            // na-tion, gra-cious, glo-rious
            ('i', 'a' | 'o' | 'u') => {
                !"tcsxg".contains(before) && !(rest.starts_with("ous") && "rv".contains(before))
            }
            ('i', 'e') => {
                (rest.starts_with("er") && "rl".contains(before))
                    || rest.starts_with("et")
                    || rest == "est"
                    || (rest.starts_with("en") && !"rf".contains(before))
            }
            ('u', 'a' | 'o') => true,
            ('u', 'e') => rest.starts_with("el"),
            (_, 'i') => rest.starts_with("ing"),
            _ => false,
        }
    }

    /// Which letters are sung as vowels.
    fn voiced(letters: &[char], end: usize) -> Vec<bool> {
        let is_vowel = |c: char| "aeiouyàáâèéêëìíîïòóôùúûüæœ".contains(c);
        let mut voiced: Vec<bool> = (0..letters.len())
            .map(|i| {
                let next = letters.get(i + 1).copied().unwrap_or(' ');
                match letters[i] {
                    'y' => !is_vowel(next), // yon-der, but Ma-ry
                    // queen, guard
                    'u' => {
                        let before = if i == 0 { ' ' } else { letters[i - 1] };
                        before != 'q' && !(before == 'g' && is_vowel(next))
                    }
                    c => is_vowel(c),
                }
            })
            .collect();
        let word: String = letters[..end].iter().collect();
        // Whether there is a vowel left when the one at `i` is silent, and a
        // consonant stands before it.
        let can_be_silent =
            |i: usize, voiced: &[bool]| !voiced[i - 1] && voiced[..i - 1].contains(&true);
        // lit-tle, but not whole
        let is_le = |i: usize, voiced: &[bool]| {
            i >= 2 && letters[i - 1] == 'l' && !voiced[i - 2] && letters[i - 2] != 'l'
        };
        let silent = if word.ends_with('e') {
            Some(end - 1).filter(|&i| i >= 2 && !is_le(i, &voiced))
        } else if word.ends_with("ed") {
            Some(end - 2)
                .filter(|&i| i >= 2 && !"td".contains(letters[i - 1]) && !is_le(i, &voiced))
        } else if word.ends_with("es") {
            let hisses = |i: usize| {
                "szxcg".contains(letters[i - 1])
                    || (letters[i - 1] == 'h' && "cs".contains(letters[i - 2]))
            };
            Some(end - 2).filter(|&i| i >= 2 && !hisses(i) && !is_le(i, &voiced))
        } else {
            // peace-ful
            ["ly", "less", "ness", "ful", "ment", "ments"]
                .iter()
                .find_map(|ending| word.strip_suffix(ending))
                .filter(|stem| stem.ends_with('e'))
                .map(|stem| stem.chars().count() - 1)
                .filter(|&i| i >= 2 && !is_le(i, &voiced))
        };
        if let Some(i) = silent.filter(|&i| can_be_silent(i, &voiced)) {
            voiced[i] = false;
        }
        voiced
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_split_as_hymnals_print_them() {
        for word in [
            "Ma-ry",
            "shep-herds",
            "keep-ing",
            "won-der",
            "an-gels",
            "glo-ry",
            "with-in",
            "a-dore",
            "sal-va-tion",
            "Beth-le-hem",
            "ho-li-er",
            "man-ger",
            "sto-ry",
            "run-ning",
            "a-bide",
            "lit-tle",
            "peo-ple",
            "wick-ed",
            "glad-ness",
            "peace-ful",
            "Ga-li-lee",
            "praise",
            "blessed",
            "come",
            "loved",
            "taxed",
            "want-ed",
            "voi-ces",
            "lies",
            "queen",
            "yon-der",
            "be-ing",
            "li-on",
            "eyes",
            "Al-le-lu-ia",
            "swad-dled",
            "sole-ly",
            "guard",
            "Chris-tian",
            "guide",
            "sing-ing",
        ] {
            assert_eq!(Syllables::of(&word.replace('-', "")).join("-"), word);
        }
    }

    #[test]
    fn signs_stay_with_their_syllable() {
        for (word, parts) in [
            ("‘Shepherds,", &["‘Shep", "herds,"][..]),
            ("Mary’s", &["Ma", "ry’s"]),
            ("lookéd", &["look", "éd"]),
            ("heav’nly", &["heav’n", "ly"]),
            ("o’er", &["o’er"]),
            ("&c.", &["&c."]),
            ("—", &["—"]),
            ("", &[]),
        ] {
            assert_eq!(Syllables::of(word), parts, "{word}");
        }
    }

    #[test]
    fn a_printed_hyphen_is_kept_apart_from_a_syllable_mark() {
        // Under the notes a hyphen marks a syllable.
        assert_eq!(Syllables::sung("re-joice"), ["re", "joice"]);
        assert_eq!(Syllables::sung("nothing"), ["noth", "ing"]);
        // In a plain verse it is a part of the word.
        assert_eq!(Syllables::printed("stable-floor"), ["sta", "ble-", "floor"]);
        assert_eq!(Syllables::printed("Mary"), ["Ma", "ry"]);
    }
}
