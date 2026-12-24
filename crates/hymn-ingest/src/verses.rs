//! Find a hymn's verses in the OCR text of its pages.
//!
//! The first verse stands under the notes, broken into syllables and mixed with
//! the noise that OCR makes out of music. The other verses follow as plain
//! lines, each with a number, which OCR often misreads.

use crate::segment::PageHead;

/// The words of one hymn, as far as OCR could read them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Verses {
    /// The words that stand under the notes, syllables joined by `-`. The line
    /// ends of the verse are not known. Empty when nothing was readable.
    pub under_notes: String,
    /// The verses printed as plain lines, in order.
    pub stanzas: Vec<Vec<String>>,
}

/// What one line of OCR text is.
enum Kind<'a> {
    /// A number, or what OCR made of it, and the words after it.
    Start(&'a str),
    /// Words.
    Words(&'a str),
    /// A page number: no part of the words, but no break either.
    PageNumber,
    /// Anything else.
    Noise,
}

impl Verses {
    /// Fewer lines than this are no verse, but words between two staves.
    const SHORTEST: usize = 3;
    /// A verse number may be this much higher than the last one that OCR read.
    const LARGEST_STEP: u32 = 8;
    const VOWELS: &'static str = "aeiouAEIOUéèëáóôÉ";

    /// Read the pages of one hymn, in order.
    pub fn read(pages: &[&str]) -> Verses {
        let mut verses = Verses::default();
        let mut under_notes = Vec::new();
        let mut last_number = 0;
        for (i, page) in pages.iter().enumerate() {
            let lines = page.lines().map(str::trim).filter(|l| !l.is_empty());
            // The first page opens with the title.
            let lines = lines.skip(usize::from(i == 0));
            let mut block: Vec<&str> = Vec::new();
            for line in lines {
                match Self::kind(line, &mut last_number) {
                    Kind::PageNumber => {}
                    Kind::Words(words) => block.push(words),
                    Kind::Start(words) => {
                        verses.close(&mut block, &mut under_notes);
                        block.extend(Some(words).filter(|w| !w.is_empty()));
                    }
                    Kind::Noise => verses.close(&mut block, &mut under_notes),
                }
            }
            verses.close(&mut block, &mut under_notes);
        }
        verses.split_joined();
        verses.under_notes = Self::join_syllables(&under_notes);
        verses
    }

    /// End a run of lines. A long one is a verse; the lines of a short one stood
    /// under notes.
    fn close<'a>(&mut self, block: &mut Vec<&'a str>, under_notes: &mut Vec<&'a str>) {
        let long_words: usize = block.iter().map(|l| Self::long_words(l)).sum();
        let tokens: usize = block.iter().map(|l| Self::tokens(l).count()).sum();
        if block.len() >= Self::SHORTEST && long_words * 100 >= tokens * 45 {
            self.stanzas
                .push(block.iter().map(|line| Self::clean(line)).collect());
        } else {
            let sung = |l: &&str| {
                Self::words(l) >= 4 && Self::long_words(l) >= 2 && Self::is_mostly_words(l, 80)
            };
            under_notes.extend(block.iter().copied().filter(sung));
        }
        block.clear();
    }

    fn kind<'a>(line: &'a str, last_number: &mut u32) -> Kind<'a> {
        let has_digit = line.contains(|c: char| c.is_ascii_digit());
        if has_digit && line.contains(['(', ')']) && PageHead::real_words(line) == 0 {
            return Kind::PageNumber;
        }
        if line.chars().count() <= 3 {
            return Kind::Start("");
        }
        let is_words = |l: &str| Self::long_words(l) >= 1 && Self::is_mostly_words(l, 70);
        if let Some((mark, rest)) = line.split_once(' ')
            && is_words(rest)
            && !mark.contains(char::is_alphabetic)
        {
            let number = mark.trim_end_matches(['.', ',']).parse::<u32>();
            let is_next = (*last_number + 1..=*last_number + Self::LARGEST_STEP)
                .contains(&number.clone().unwrap_or(0));
            match number {
                Ok(n) if is_next => {
                    *last_number = n;
                    return Kind::Start(rest);
                }
                // A number that does not fit is dirt before a line.
                _ if mark.contains(|c: char| c.is_ascii_digit()) => return Kind::Words(rest),
                _ if mark.chars().all(|c| "+*%:~^".contains(c)) => return Kind::Start(rest),
                _ => {}
            }
        }
        if is_words(line) {
            Kind::Words(line)
        } else {
            Kind::Noise
        }
    }

    /// Whether a token is a word or a syllable, not counting its punctuation.
    /// `&c.` is one: it stands for the rest of a refrain.
    fn is_word(token: &str) -> bool {
        if token.starts_with('&') {
            return true;
        }
        let core = token.trim_matches(|c: char| !c.is_alphanumeric());
        let mut letters = core.chars();
        match letters.next() {
            None => false,
            Some(only) if letters.as_str().is_empty() => "AaIOo".contains(only),
            Some(_) => {
                let mut in_word = true;
                let mut fits = |c: char| {
                    let capital_inside = c.is_uppercase() && in_word;
                    in_word = c.is_alphabetic();
                    !capital_inside && (in_word || "'’-‘,;:!?.".contains(c))
                };
                letters.all(&mut fits)
                    // OCR noise has only vowels or none, or capitals inside words.
                    && core.contains(|c: char| c.is_alphabetic() && !Self::VOWELS.contains(c))
                    && core.contains(|c: char| c == 'y' || Self::VOWELS.contains(c))
            }
        }
    }

    /// How many words have three letters or more. English verse is full of them.
    fn long_words(line: &str) -> usize {
        Self::tokens(line)
            .filter(|t| Self::is_word(t) && t.chars().filter(|c| c.is_alphabetic()).count() >= 3)
            .count()
    }

    /// The tokens that count: not the dashes, dots and lines that lead from one
    /// syllable to the next.
    fn tokens(line: &str) -> impl Iterator<Item = &str> {
        line.split_whitespace()
            .filter(|t| !t.chars().all(|c| "-_.—–".contains(c)))
    }

    fn words(line: &str) -> usize {
        Self::tokens(line).filter(|t| Self::is_word(t)).count()
    }

    fn is_mostly_words(line: &str, percent: usize) -> bool {
        Self::words(line) * 100 >= Self::tokens(line).count() * percent
    }

    /// A printed line without the dirt around it: a lone figure at the end, a
    /// space before a comma.
    fn clean(line: &str) -> String {
        let mut words: Vec<&str> = line.split_whitespace().collect();
        if words
            .last()
            .is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()))
        {
            words.pop();
        }
        let mut out = String::new();
        for word in words {
            if !out.is_empty() && !word.chars().all(|c| ",;:!?.".contains(c)) {
                out.push(' ');
            }
            out.push_str(word);
        }
        out
    }

    /// When OCR lost a number, two verses come out as one. The verses of a hymn
    /// are equally long, so one that is twice as long is two.
    fn split_joined(&mut self) {
        let mut lengths: Vec<usize> = self.stanzas.iter().map(Vec::len).collect();
        lengths.sort_unstable();
        // The most common length; of two, the shorter one.
        let common = lengths
            .chunk_by(|a, b| a == b)
            .rev()
            .max_by_key(|same| same.len())
            .filter(|same| same.len() >= 2)
            .map(|same| same[0]);
        let Some(common) = common else { return };
        self.stanzas = std::mem::take(&mut self.stanzas)
            .into_iter()
            .flat_map(|stanza| {
                if stanza.len() % common == 0 {
                    stanza.chunks(common).map(<[String]>::to_vec).collect()
                } else {
                    vec![stanza]
                }
            })
            .collect();
    }

    /// The words under the notes as one line: `Je - sus Chris-tian` becomes
    /// `Je-sus Chris-tian`.
    fn join_syllables(lines: &[&str]) -> String {
        let mut out = String::new();
        let mut glue = true;
        for token in lines.iter().flat_map(|line| line.split_whitespace()) {
            let core = token.trim_matches(['-', '_', '—', '–']);
            // The verse number before the first word.
            let core = core.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
            let dashed = |c: Option<char>| c == Some('-');
            if core.chars().all(|c| c == '.') {
                glue |= token.contains('-') && !out.is_empty();
                continue;
            }
            glue |= dashed(token.chars().next()) && !out.is_empty();
            if core.chars().all(|c| ",;:!?".contains(c)) {
                out.push_str(core);
                continue;
            }
            if !out.is_empty() {
                out.push(if glue { '-' } else { ' ' });
            }
            out.push_str(core);
            glue = dashed(token.chars().last());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        /// The first words of every verse, and how many lines it has.
        fn starts(verses: &Verses) -> Vec<(String, usize)> {
            verses
                .stanzas
                .iter()
                .map(|s| {
                    (
                        s[0].split(' ').take(3).collect::<Vec<_>>().join(" "),
                        s.len(),
                    )
                })
                .collect()
        }

        fn is(verses: &Verses, expected: &[(&str, usize)]) {
            let expected: Vec<_> = expected.iter().map(|(s, n)| (s.to_string(), *n)).collect();
            assert_eq!(Self::starts(verses), expected);
        }
    }

    // Every text below is what tesseract made of a real page.

    #[test]
    fn verses_with_numbers_at_the_line_and_one_misread() {
        let page = "2 In Bethlehem, in Jewry,\nThis blessed Babe was borz,\nO tidings, &c.\n\
             3 From God our Heavenly Father,\nA blessed Angel came;\nO tidings, &c.\n\
             4 ‘Fear not then,” said the Angel,\n“ Let nothing you affright,\nO tidings, &c.\n\
             + Now to the Lord sing praises,\nAnd with true love and brotherhood 1\n\
             O tidings, &c.\n30)\n";
        let verses = Verses::read(&["1 God rest pou merrp, Gentlemen.", page]);
        Fixture::is(
            &verses,
            &[
                ("In Bethlehem, in", 3),
                ("From God our", 3),
                ("‘Fear not then,”", 3),
                ("Now to the", 3),
            ],
        );
        assert_eq!(verses.stanzas[3][1], "And with true love and brotherhood");
    }

    #[test]
    fn verses_between_music_and_blank_lines() {
        let page = "oe Ca P___ | Pa yl\n\
             Christ is born to- day! .. Christ is born to - day!\n\
             fi) oS io =. ee Pp\n——————\n2.\n\nGood Christian men, rejoice\n\
             With heart, and soul, and voice;\n\nNow ye hear of endless bliss:\n\nJoy! Joy!\n\n\
             3.\n\nGood Christian men, rejoice\nWith heart, and soul, and voice;\n\n\
             Now ye need not fear the grave:\n\nPeace! Peace!\n\n(17)\n";
        let verses = Verses::read(&["8 Good Christian men, rejoice.", page]);
        Fixture::is(
            &verses,
            &[("Good Christian men,", 4), ("Good Christian men,", 4)],
        );
        assert_eq!(verses.stanzas[0][3], "Joy! Joy!");
        assert_eq!(
            verses.under_notes,
            "Christ is born to-day! Christ is born to-day!"
        );
    }

    #[test]
    fn a_verse_whose_number_is_lost_is_split_from_the_one_before() {
        let page = "Fy\nTenor Solo. ‘Hither, page, and stand by me,\nIf thou know’st it, telling,\n\
             By Saint Agnes’ fountain.”\n\
             3.\nBring me pine-logs hither;\nThrough the rude wind’s wild lament ,\n\
             And the bitter weather.\n\
             Treble Solo. ‘‘Sire, the night is darker now,\nAnd the wind blows stronger;\n\
             Freeze thy blood less coldly.”\n\
             5.\nChorus. In his master’s steps he trod.\nWhere the snow lay dinted;\n\
             Shall yourselves find blessing.\n(21 )\n";
        let verses = Verses::read(&["10 Good King Wenceslas", page]);
        Fixture::is(
            &verses,
            &[
                ("Tenor Solo. ‘Hither,", 3),
                ("Bring me pine-logs", 3),
                ("Treble Solo. ‘‘Sire,", 3),
                ("Chorus. In his", 3),
            ],
        );
        assert_eq!(verses.stanzas[1][1], "Through the rude wind’s wild lament,");
    }

    #[test]
    fn a_figure_that_does_not_fit_is_no_new_verse() {
        let page = "8 To teach us humility all this was done,\nA manger His cradle who came from above,\n\
             The great God of mercy, of peace, and of love.\n5 Aye and therefore, &c.\n(7)\n";
        let verses = Verses::read(&["", page]);
        // Verses 2 to 7 can be on an earlier page, so 8 may come first.
        assert_eq!(verses.stanzas.len(), 1);
        assert_eq!(verses.stanzas[0].len(), 4);
        assert_eq!(verses.stanzas[0][3], "Aye and therefore, &c.");
    }

    #[test]
    fn the_words_under_the_notes_become_one_line_of_syllables() {
        let page = "8 Good Christian men, rejoice.\nnp ——\n| 4 2 i\n‘A ee ee ee v\n\
             1. Good Chris-tian men, re -joice . . With heart, and soul, and\nSTS\n\
             mfn J All N nN] N N\nvoice ; Give ye heed to what we say: News! News!\n\
             [ N A N ; NN fz fz\n_ Je - sus Christ is born to-day: Ox and ass _ be -\n\
             aod Pi Pe « SID\n- fore Him bow, And He is in the man-ger now.\n|\n( 16 )\n";
        let verses = Verses::read(&[page]);
        assert_eq!(verses.stanzas, Vec::<Vec<String>>::new());
        assert_eq!(
            verses.under_notes,
            "Good Chris-tian men, re-joice With heart, and soul, and voice; \
             Give ye heed to what we say: News! News! Je-sus Christ is born to-day: \
             Ox and ass be-fore Him bow, And He is in the man-ger now."
        );
    }

    #[test]
    fn music_noise_is_neither_a_verse_nor_words() {
        let page = "Last Verse.\nfa Semi-Cuorus.\nama coal bo BE Ra BE ae a a ere\n\
             a 2 ae eae eee\nt a ar a ee pee oe\n\
             Sleep, Ho-ly Babe! up-ae eee Sanremo | reveal ce-\nee eel eee eee el = ee [= oe\n\
             on Thy mo-ther’s breast; Great Lord of earth\n";
        let verses = Verses::read(&["", page]);
        assert_eq!(verses.stanzas, Vec::<Vec<String>>::new());
        assert!(
            verses
                .under_notes
                .ends_with("on Thy mo-ther’s breast; Great Lord of earth"),
            "{}",
            verses.under_notes
        );
        assert!(
            !verses.under_notes.contains("ere"),
            "{}",
            verses.under_notes
        );
        assert!(
            !verses.under_notes.contains("pee"),
            "{}",
            verses.under_notes
        );
    }

    #[test]
    fn nothing_readable_gives_nothing() {
        assert_eq!(Verses::read(&[]), Verses::default());
        assert_eq!(Verses::read(&["", "~~ —| =\n|| 3"]), Verses::default());
    }
}
