//! Put the words of a page in the order in which a person reads them.
//!
//! OCR reads straight across the page. Where the verses stand in two columns,
//! every line it gives is one of the left verse and one of the right. The places
//! of the words show the empty strip between the columns.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::index::Word;
use crate::verses::Verses;

/// The words of one page, line by line.
pub struct Columns {
    lines: Vec<Vec<Word>>,
    /// The width of the page, in dots.
    width: usize,
}

/// Lines that stand in two columns, and the empty strip between them.
struct Region {
    lines: Range<usize>,
    strip: (usize, usize),
}

impl Region {
    /// Whether a word stands in the left column.
    fn is_left(&self, word: &Word) -> bool {
        word.x + word.width / 2 < usize::midpoint(self.strip.0, self.strip.1)
    }

    /// A line cut in two. A number at the end of the left part is the verse
    /// number of the right column, which hangs before it.
    fn cut<'a>(&self, line: &'a [Word]) -> (Vec<&'a Word>, Vec<&'a Word>) {
        let (mut left, mut right): (Vec<_>, Vec<_>) = line.iter().partition(|w| self.is_left(w));
        let is_number = |w: &&Word| w.text.chars().all(|c| c.is_ascii_digit());
        if left.len() > 1 && !right.is_empty() {
            right.splice(0..0, left.pop_if(|w| is_number(w)));
        }
        (left, right)
    }
}

impl Columns {
    /// Fewer lines side by side than this are chance.
    const SHORTEST: i32 = 4;
    /// The strip is at least this part of the page wide. The gap between two
    /// words is about one part in 96, the narrowest strip one in 78.
    const NARROWEST: usize = 80;
    /// Stands in the text where a column ends. The verses on both sides of it
    /// are not one verse.
    pub const BREAK: &'static str = "—";

    /// The text of a page, from tesseract's table: the left column first, then
    /// the right one.
    pub fn text(tsv: &str) -> String {
        let page = Self::read(tsv);
        let mut out = Vec::new();
        page.write(0..page.lines.len(), &mut out);
        out.iter().map(|line| format!("{line}\n")).collect()
    }

    fn read(tsv: &str) -> Columns {
        let mut lines: BTreeMap<_, Vec<Word>> = BTreeMap::new();
        for word in Word::all(tsv) {
            lines.entry(word.line).or_default().push(word);
        }
        // The first row that is about the page itself.
        let page = tsv.lines().find_map(|row| row.strip_prefix("1\t"));
        let width = page.and_then(|row| row.split('\t').nth(7)?.parse().ok());
        Columns {
            lines: lines.into_values().collect(),
            width: width.unwrap_or(0),
        }
    }

    fn write(&self, lines: Range<usize>, out: &mut Vec<String>) {
        let Some(region) = self.region(lines.clone()) else {
            out.extend(self.lines[lines].iter().map(Self::join));
            return;
        };
        self.write(lines.start..region.lines.start, out);
        let cut = self.lines[region.lines.clone()].iter();
        let (left, right): (Vec<_>, Vec<_>) = cut.map(|line| region.cut(line)).unzip();
        for column in [left, right] {
            let column = column.into_iter().filter(|line| !line.is_empty());
            out.extend(column.map(Self::join));
            out.push(Self::BREAK.to_owned());
        }
        self.write(region.lines.end..lines.end, out);
    }

    /// The lines among these that show two columns best.
    fn region(&self, lines: Range<usize>) -> Option<Region> {
        let mut best: Option<(i32, Region)> = None;
        for first in lines.clone() {
            let mut strips = vec![(0, self.width)];
            for last in first..lines.end {
                strips = strips
                    .into_iter()
                    .flat_map(|strip| self.open(strip, last))
                    .collect();
                if strips.is_empty() {
                    break;
                }
                for strip in strips.iter().filter(|strip| self.is_central(**strip)) {
                    let region = Region {
                        lines: first..last + 1,
                        strip: *strip,
                    };
                    let score = self.score(&region);
                    if score >= best.as_ref().map_or(Self::SHORTEST, |(best, _)| best + 1) {
                        best = Some((score, region));
                    }
                }
            }
        }
        let (_, mut region) = best?;
        while region.lines.start > lines.start && self.belongs(&region, region.lines.start - 1) {
            region.lines.start -= 1;
        }
        while region.lines.end < lines.end && self.belongs(&region, region.lines.end) {
            region.lines.end += 1;
        }
        Some(region)
    }

    /// The parts of a strip that stay empty in this line.
    fn open(&self, (from, to): (usize, usize), line: usize) -> Vec<(usize, usize)> {
        let mut words: Vec<_> = self.lines[line]
            .iter()
            .filter(|w| Self::counts(w))
            .collect();
        words.sort_by_key(|w| w.x);
        let mut open = Vec::new();
        let mut at = from;
        for word in words {
            open.push((at, word.x.min(to)));
            at = at.max(word.x + word.width);
        }
        open.push((at, to));
        open.retain(|(a, b)| *b >= *a + (self.width / Self::NARROWEST).max(1));
        open
    }

    /// Specks and dots do not close a strip.
    fn counts(word: &Word) -> bool {
        word.text.contains(char::is_alphanumeric)
    }

    /// Two columns share the page evenly. Labels beside the verses do not.
    fn is_central(&self, (from, to): (usize, usize)) -> bool {
        (self.width * 4..=self.width * 6).contains(&(usize::midpoint(from, to) * 10))
    }

    /// How many more lines have words on both sides than have not.
    fn score(&self, region: &Region) -> i32 {
        let is_verse = |words: &[&Word]| {
            let text = Self::join(words.iter().copied());
            Verses::long_words(&text) >= 1 && Verses::is_mostly_words(&text, 60)
        };
        let lines = self.lines[region.lines.clone()].iter();
        lines
            .map(|line| {
                let (left, right) = region.cut(line);
                if is_verse(&left) && is_verse(&right) {
                    1
                } else {
                    -1
                }
            })
            .sum()
    }

    /// Whether a line next to the region is part of it: the verse numbers above
    /// it, or the last line of the longer column. Words on both sides are not:
    /// `score` has seen that they are no verses.
    fn belongs(&self, region: &Region, line: usize) -> bool {
        let (from, to) = region.strip;
        let line = &self.lines[line];
        let mut words = line.iter().filter(|w| Self::counts(w));
        let is_left = words.clone().all(|w| w.x + w.width <= from);
        let is_right = words.clone().all(|w| w.x >= to);
        let is_open = words.all(|w| w.x + w.width <= from || w.x >= to);
        let text = Self::join(line);
        let is_numbers = line.len() <= 3 && Verses::long_words(&text) == 0;
        let is_words = Verses::long_words(&text) >= 1 && Verses::is_mostly_words(&text, 70);
        (is_open && is_numbers) || ((is_left || is_right) && is_words)
    }

    fn join<'a>(words: impl IntoIterator<Item = &'a Word>) -> String {
        let words: Vec<&str> = words.into_iter().map(|w| w.text.as_str()).collect();
        words.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        /// Tesseract's table of a page. Every line is given as pieces of text and
        /// the place where each starts. A letter is 10 dots wide, the page 1000.
        fn tsv(lines: &[&[(usize, &str)]]) -> String {
            let mut out =
                String::from("level\tpage_num\n1\t1\t0\t0\t0\t0\t0\t0\t1000\t1500\t-1\t\n");
            for (i, pieces) in lines.iter().enumerate() {
                for (start, text) in *pieces {
                    let mut x = *start;
                    for word in text.split(' ') {
                        let width = word.chars().count() * 10;
                        out += &format!(
                            "5\t1\t1\t1\t{}\t1\t{x}\t{}\t{width}\t20\t90\t{word}\n",
                            i + 1,
                            i * 30
                        );
                        x += width + 10;
                    }
                }
            }
            out
        }

        fn text(lines: &[&[(usize, &str)]]) -> Vec<String> {
            let text = Columns::text(&Self::tsv(lines));
            text.lines().map(str::to_owned).collect()
        }
    }

    #[test]
    fn the_left_column_comes_before_the_right_one() {
        let lines = Fixture::text(&[
            &[(100, "16 Waken! Christian children.")],
            &[
                (100, "2 Up! 'tis meet to welcome,"),
                (520, "6 Fear not then to enter,"),
            ],
            &[(120, "With a joyous lay,"), (540, "Though we cannot bring")],
            &[
                (100, "Christ, the King of Glory,"),
                (520, "Gold, or myrrh, or incense"),
            ],
            &[(120, "Born for us to-day."), (540, "Fitting for a King.")],
            &[(480, "( 37)")],
        ]);
        assert_eq!(
            lines,
            [
                "16 Waken! Christian children.",
                "2 Up! 'tis meet to welcome,",
                "With a joyous lay,",
                "Christ, the King of Glory,",
                "Born for us to-day.",
                Columns::BREAK,
                "6 Fear not then to enter,",
                "Though we cannot bring",
                "Gold, or myrrh, or incense",
                "Fitting for a King.",
                Columns::BREAK,
                "( 37)",
            ]
        );
    }

    #[test]
    fn verse_numbers_go_with_their_columns() {
        // Above the verses, and a number that hangs left of its column.
        let lines = Fixture::text(&[
            &[(250, "3."), (700, "6.")],
            &[
                (100, "The Child then spake to her,"),
                (520, "Now tell me, sweetest Lord,"),
            ],
            &[
                (100, "And to the maiden said,"),
                (520, "Thou art my love and dear,"),
            ],
            &[
                (100, "Right sure I am a King,"),
                (520, "How shall I nurse Thee now,"),
            ],
            &[
                (100, "Though in a crib my bed."),
                (370, "7"),
                (520, "And make Thee glad."),
            ],
        ]);
        assert_eq!(lines[0], "3.");
        assert_eq!(lines[4], "Though in a crib my bed.");
        assert_eq!(lines[6], "6.");
        assert_eq!(lines[10], "7 And make Thee glad.");
    }

    #[test]
    fn a_last_verse_in_the_middle_comes_after_both_columns() {
        let two: &[(usize, &str)] = &[
            (100, "Once again the Holy Night"),
            (520, "Yea, if others stand apart"),
        ];
        let lines = Fixture::text(&[
            two,
            two,
            two,
            two,
            &[(250, "Thou that once in stable cold,")],
            &[(250, "Wast in babe-clothes sweetly lying")],
        ]);
        assert_eq!(lines[4], Columns::BREAK);
        assert_eq!(lines[9], Columns::BREAK);
        assert_eq!(lines[10], "Thou that once in stable cold,");
        assert_eq!(lines.len(), 12);
    }

    #[test]
    fn a_column_that_is_one_line_longer_stays_together() {
        let two: &[(usize, &str)] = &[
            (100, "Once again the Holy Night"),
            (520, "Yea, if others stand apart"),
        ];
        let lines = Fixture::text(&[two, two, two, two, &[(100, "And the last line.")]]);
        assert_eq!(lines[4], "And the last line.");
        assert_eq!(lines[5], Columns::BREAK);
    }

    #[test]
    fn a_sung_line_above_the_columns_stays_whole() {
        let two: &[(usize, &str)] = &[
            (100, "Once again the Holy Night"),
            (520, "Yea, if others stand apart"),
        ];
        let sung: &[(usize, &str)] = &[(100, "busy in-ter-ra Pax ho-mi"), (560, "De Ne")];
        let lines = Fixture::text(&[sung, two, two, two, two]);
        assert_eq!(lines[0], "busy in-ter-ra Pax ho-mi De Ne");
    }

    #[test]
    fn one_column_stays_as_it_is() {
        // The gaps between words stand above each other in no more than three
        // lines, as happens by chance.
        let gap: &[(usize, &str)] = &[(100, "With heart, and soul,"), (520, "and voice,")];
        let one: &[(usize, &str)] = &[(100, "Nevertheless-the-faithful-shepherds sang aloud")];
        let page = [gap, gap, gap, one, one, gap, one];
        let lines = Fixture::text(&page);
        assert_eq!(lines.len(), 7);
        assert_eq!(lines[0], "With heart, and soul, and voice,");
    }

    #[test]
    fn labels_beside_the_verses_are_no_column() {
        let lines = Fixture::text(&[
            &[(20, "Solo."), (200, "Sweetly smiles the Rose of Sharon,")],
            &[(20, "Solo."), (200, "Lofty cedars kiss the ground,")],
            &[
                (20, "Chorus."),
                (200, "Deserts bloom with great rejoicing,"),
            ],
            &[(20, "Chorus."), (200, "Isles with glorious mirth resound.")],
            &[
                (20, "Tenor."),
                (200, "Heavenly throngs His birth attending"),
            ],
        ]);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "Solo. Sweetly smiles the Rose of Sharon,");
    }

    #[test]
    fn noise_from_the_music_is_no_column() {
        let line: &[(usize, &str)] = &[(100, "ee eS — |"), (520, "~~ ay oOo Ss")];
        assert_eq!(Fixture::text(&[line; 6]).len(), 6);
        assert_eq!(Columns::text(""), "");
    }
}
