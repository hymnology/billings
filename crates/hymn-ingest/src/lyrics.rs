//! Cut a hymn's words into lines and syllables.
//!
//! The verses after the first are printed line by line, so they show how many
//! lines a verse has and how long each is. With that, and with the capital that
//! starts nearly every line, the first verse can be cut too: under the notes its
//! line ends are not printed.

use hymn_kernel::text::{Line, Refrain, Stanza, Syllable};

use crate::syllables::Syllables;
use crate::verses::Verses;

/// The words of a hymn, line by line.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Lyrics {
    /// The first verse, when it was readable, and the others.
    pub stanzas: Vec<Stanza>,
    /// The chorus, when the other verses shorten it to `&c.`
    pub refrain: Option<Refrain>,
    /// How many syllables each line of the music may have, one entry for a line:
    /// what the first verse has, and what is usual in the others. An entry can be
    /// empty.
    pub lengths: Vec<Vec<usize>>,
    /// The lines of the first verse that were not found, counted from 1. They are
    /// in the stanza as [`Lyrics::LOST`].
    pub lost: Vec<usize>,
}

/// The way to one place in the first verse.
#[derive(Clone)]
struct Way {
    cost: usize,
    /// Where each line ends. A line that was not read ends where it starts.
    ends: Vec<usize>,
}

impl Lyrics {
    /// Stands for a line that was not read.
    pub const LOST: &'static str = "???";
    /// A cut before a small letter, and one after a word without a sign.
    const SMALL_LETTER: usize = 5;
    const NO_SIGN: usize = 2;
    /// An expected line that is not there.
    const LOST_LINE: usize = 5;
    /// One syllable more or less costs 1, up to this.
    const MOST_FOR_LENGTH: usize = 6;
    /// Words after the last expected line.
    const LEFT_OVER: usize = 3;
    /// A line of more words than this is none.
    const LONGEST: usize = 24;
    /// A line that nobody expects has at least so many syllables.
    const SHORTEST: usize = 4;

    /// Cut the words of one hymn.
    pub fn new(verses: &Verses) -> Lyrics {
        let mut others: Vec<Vec<Line>> = verses
            .stanzas
            .iter()
            .map(|lines| lines.iter().map(|l| Self::printed_line(l)).collect())
            .collect();
        let (expected, is_shortened) = Self::expected(&others);

        let words: Vec<Vec<String>> = Self::unglued(&verses.under_notes)
            .iter()
            .map(|word| Syllables::sung(word))
            .filter(|parts| !parts.is_empty())
            .collect();
        let mut first = Vec::new();
        let mut from = 0;
        for end in Self::ends(&words, &expected, is_shortened) {
            first.push(Self::line(&words[from..end]));
            from = end;
        }
        let lines = first.len().max(expected.len());
        let lengths = (0..lines)
            .map(|i| {
                let own = first.get(i).map(Line::syllable_count).filter(|n| *n > 0);
                own.into_iter().chain(expected.get(i).copied()).collect()
            })
            .collect();
        let is_lost = |line: &Line| line.syllables.is_empty();
        let lost = (1..).zip(&first).filter(|(_, line)| is_lost(line));
        let lost = lost.map(|(number, _)| number).collect();
        for line in first.iter_mut().filter(|line| line.syllables.is_empty()) {
            *line = Self::line(&[vec![Self::LOST.to_owned()]]);
        }

        // What comes after the lines of a verse is the chorus.
        let chorus = if is_shortened && first.len() > expected.len() {
            first.split_off(expected.len())
        } else {
            Vec::new()
        };
        if !chorus.is_empty() {
            for lines in &mut others {
                lines.pop_if(|line| Self::is_shortened(line));
            }
        }
        let stanzas = Some(first).into_iter().chain(others);
        Lyrics {
            stanzas: stanzas
                .filter(|lines| !lines.is_empty())
                .map(|lines| Stanza { lines })
                .collect(),
            refrain: (!chorus.is_empty()).then_some(Refrain { lines: chorus }),
            lengths,
            lost,
        }
    }

    /// The usual number of syllables in each line of a verse, and whether the
    /// verses end with a shortened chorus. The chorus has no number.
    fn expected(others: &[Vec<Line>]) -> (Vec<usize>, bool) {
        let count = |lines: usize| others.iter().filter(|o| o.len() == lines).count();
        // The most common number of lines; of two, the smaller one.
        let lines = others.iter().map(Vec::len);
        let Some(lines) = lines.max_by_key(|&n| (count(n), std::cmp::Reverse(n))) else {
            return (Vec::new(), false);
        };
        let usual: Vec<_> = others.iter().filter(|o| o.len() == lines).collect();
        let shortened = usual
            .iter()
            .filter(|o| o.last().is_some_and(Self::is_shortened))
            .count();
        let is_shortened = shortened * 2 >= usual.len();
        let expected = (0..lines - usize::from(is_shortened))
            .map(|i| {
                let mut counts: Vec<_> = usual.iter().map(|o| o[i].syllable_count()).collect();
                counts.sort_unstable();
                counts[(counts.len() - 1) / 2]
            })
            .collect();
        (expected, is_shortened)
    }

    /// `Nowell, &c.`
    fn is_shortened(line: &Line) -> bool {
        line.syllables.iter().any(|s| s.text.contains("&c"))
    }

    /// Where the lines of the first verse end, as word numbers.
    fn ends(words: &[Vec<String>], expected: &[usize], is_shortened: bool) -> Vec<usize> {
        if words.is_empty() {
            return Vec::new();
        }
        let count = words.len();
        let mut before = vec![0]; // Syllables before each word.
        for word in words {
            before.push(before[before.len() - 1] + word.len());
        }
        let cut = |at: usize| {
            if at < count {
                Self::cut_cost(words, at)
            } else {
                0
            }
        };

        let mut ways: Vec<Option<Way>> = vec![None; count + 1];
        ways[0] = Some(Way {
            cost: 0,
            ends: Vec::new(),
        });
        for length in expected {
            let mut next: Vec<Option<Way>> = vec![None; count + 1];
            for (from, way) in ways.iter().enumerate() {
                let Some(way) = way else { continue };
                let reach = next.iter_mut().enumerate().skip(from);
                for (to, slot) in reach.take(Self::LONGEST + 1) {
                    let cost = if to == from {
                        Self::LOST_LINE
                    } else {
                        let off = (before[to] - before[from]).abs_diff(*length);
                        off.min(Self::MOST_FOR_LENGTH) + cut(to)
                    };
                    let cost = way.cost + cost;
                    // Of two equal ways, the one that loses the later line.
                    if slot.as_ref().is_none_or(|best| cost <= best.cost) {
                        let mut ends = way.ends.clone();
                        ends.push(to);
                        *slot = Some(Way { cost, ends });
                    }
                }
            }
            ways = next;
        }
        let left_over = |at: usize| {
            if at < count && !is_shortened && !expected.is_empty() {
                Self::LEFT_OVER
            } else {
                0
            }
        };
        let best = (0..).zip(ways).filter_map(|(at, way)| Some((at, way?)));
        let best = best.min_by_key(|(at, way)| way.cost + left_over(*at));
        let (mut from, mut ends) = best.map_or((0, Vec::new()), |(at, way)| (at, way.ends));
        // The rest has no pattern: cut where a line can start.
        for at in from + 1..count {
            if cut(at) == 0 && before[at] - before[from] >= Self::SHORTEST {
                ends.push(at);
                from = at;
            }
        }
        if ends.last() != Some(&count) {
            ends.push(count);
        }
        ends
    }

    /// What it costs to start a line with this word.
    fn cut_cost(words: &[Vec<String>], at: usize) -> usize {
        let first = words[at].iter().flat_map(|s| s.chars());
        let is_small = !first
            .clone()
            .find(|c| c.is_alphabetic())
            .is_some_and(char::is_uppercase);
        let last = words[at - 1].last().map_or("", String::as_str);
        let last = last.trim_end_matches(['"', '”', '’', '\'']);
        let has_sign = last.ends_with([',', ';', ':', '.', '!', '?']);
        usize::from(is_small) * Self::SMALL_LETTER + usize::from(!has_sign) * Self::NO_SIGN
    }

    /// The words of a line. OCR glues words together: `bow,And`, `greatGod`.
    fn unglued(line: &str) -> Vec<String> {
        let mut out = String::new();
        let mut last = ' ';
        for c in line.chars() {
            let after_sign = ",;:!?.".contains(last) && c.is_alphabetic();
            if after_sign || (last.is_lowercase() && c.is_uppercase()) {
                out.push(' ');
            }
            out.push(c);
            last = c;
        }
        out.split_whitespace().map(str::to_owned).collect()
    }

    fn printed_line(line: &str) -> Line {
        let words = Self::unglued(line);
        let words: Vec<_> = words.iter().map(|w| Syllables::printed(w)).collect();
        Self::line(&words)
    }

    fn line(words: &[Vec<String>]) -> Line {
        let syllables = words.iter().flat_map(|parts| {
            parts.iter().enumerate().map(|(i, part)| Syllable {
                text: part.clone(),
                starts_word: i == 0,
            })
        });
        Line {
            syllables: syllables.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        fn lyrics(under_notes: &str, stanzas: &[&[&str]]) -> Lyrics {
            Lyrics::new(&Verses {
                under_notes: under_notes.into(),
                stanzas: stanzas
                    .iter()
                    .map(|lines| lines.iter().map(|l| l.to_string()).collect())
                    .collect(),
            })
        }

        fn lines(lines: &[Line]) -> Vec<String> {
            lines.iter().map(Line::text).collect()
        }
    }

    const KING: &[&str] = &[
        "Hither, page, and stand by me,",
        "If thou know’st it, telling,",
        "Yonder peasant, who is he?",
        "Where and what his dwelling?",
    ];

    #[test]
    fn the_first_verse_is_cut_like_the_others() {
        // `Wences-las` lost a mark, `Feast` starts no line, and `about,Deep` lost
        // its space.
        let lyrics = Fixture::lyrics(
            "Good King Wences-las look’d out On the Feast of Ste-phen When the snow lay round \
             a-bout,Deep, and crisp, and e-ven:",
            &[KING, KING],
        );
        assert_eq!(
            Fixture::lines(&lyrics.stanzas[0].lines),
            [
                "Good King Wenceslas look’d out",
                "On the Feast of Stephen",
                "When the snow lay round about,",
                "Deep, and crisp, and even:"
            ]
        );
        assert_eq!(lyrics.stanzas.len(), 3);
        assert_eq!(lyrics.stanzas[1].lines[1].syllable_count(), 6);
        assert_eq!(lyrics.lengths, [[6, 7], [6, 6], [7, 7], [6, 6]]);
        assert!(lyrics.lost.is_empty() && lyrics.refrain.is_none());
    }

    #[test]
    fn a_line_that_was_not_read_leaves_a_mark() {
        let lyrics = Fixture::lyrics(
            "On the Feast of Ste-phen, When the snow lay round a-bout, Deep, and crisp, and e-ven:",
            &[KING, KING],
        );
        let lines = Fixture::lines(&lyrics.stanzas[0].lines);
        assert_eq!(lines[..2], ["???", "On the Feast of Stephen,"]);
        assert_eq!(lyrics.lost, [1]);
        assert_eq!(lyrics.lengths[0], [7]);
    }

    #[test]
    fn a_shortened_chorus_is_written_once() {
        let star: &[&str] = &["They lookéd up and saw a Star,", "Nowell, &c."];
        let lyrics = Fixture::lyrics(
            "The first Now-ell the An-gel did say, Now-ell, Now-ell, Born is the King of Is-ra-el.",
            &[star, star],
        );
        assert_eq!(
            Fixture::lines(&lyrics.refrain.unwrap().lines),
            ["Nowell, Nowell,", "Born is the King of Israel."]
        );
        for stanza in &lyrics.stanzas {
            assert_eq!(stanza.lines.len(), 1);
        }
        assert_eq!(lyrics.lengths.len(), 3);
    }

    #[test]
    fn without_other_verses_lines_start_with_a_capital_after_a_sign() {
        let lyrics = Fixture::lyrics("To God on high, for Christ is come, Sing we now, Joy!", &[]);
        assert_eq!(
            Fixture::lines(&lyrics.stanzas[0].lines),
            ["To God on high, for Christ is come,", "Sing we now, Joy!"]
        );
        assert_eq!(Fixture::lyrics("", &[]), Lyrics::default());
        // Without the first verse, the others still give the lengths.
        let lyrics = Fixture::lyrics("", &[KING]);
        assert_eq!(lyrics.stanzas.len(), 1);
        assert_eq!(lyrics.lengths, [[7], [6], [7], [6]]);
    }
}
