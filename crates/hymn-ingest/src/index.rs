//! The book's own index: first line, source of the words, tune and page of each
//! hymn.
//!
//! The index is a table. Each of its columns is read alone, because a program
//! that reads whole lines trips over the lines and curly braces between them.
//! Hymn numbers are then repaired: every number is in the index once, and the
//! pages rise with the numbers. What is still wrong is corrected by hand in
//! `hymnals/<slug>/index.yaml`, which always wins.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::Path;

use hymn_kernel::common::{Credit, CreditRole};
use serde::{Deserialize, Serialize};

use crate::error::IngestError;
use crate::picture::Picture;
use crate::roman::Roman;
use crate::segment::Segment;

/// What the index says about one hymn. Also the form of `index.yaml`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct IndexEntry {
    /// The hymn's number in the book.
    pub number: u32,
    /// How its words begin.
    pub first_line: String,
    /// Its title, which the index prints in brackets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Where the words are from, as printed.
    pub words: String,
    /// Where the tune is from, as printed.
    pub air: String,
    /// The printed page. `None` when it was not readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}

impl IndexEntry {
    /// `"No. LXX, p. 180"`, or only the number when the page is not known.
    pub fn place(&self) -> String {
        let number = Roman::write(self.number);
        match self.page {
            Some(page) => format!("No. {number}, p. {page}"),
            None => format!("No. {number}"),
        }
    }

    /// The people who made the words, as far as the printed note names them.
    pub fn word_credits(&self) -> Vec<Credit> {
        let (before, by) = Self::cut_at(&self.words, &["translat", "imitation"]);
        let mut credits = Vec::new();
        credits.extend(Self::credit(before, CreditRole::Author));
        credits.extend(by.and_then(|by| Self::credit(by, CreditRole::Translator)));
        credits
    }

    /// The people who made the tune, and who set it.
    pub fn air_credits(&self) -> Vec<Credit> {
        let (before, by) = Self::cut_at(&self.air, &["har", "adapted", "arranged"]);
        let mut credits = Vec::new();
        credits.extend(Self::credit(before, CreditRole::Composer));
        credits.extend(by.and_then(|by| Self::credit(by, CreditRole::Arranger)));
        credits
    }

    /// Cut a note before the first word that starts with one of `starts` and has
    /// a "by" after it: "Har. by J. S." is cut, "Harleian MS." is not. The second
    /// part is who follows the "by".
    fn cut_at<'a>(note: &'a str, starts: &[&str]) -> (&'a str, Option<&'a str>) {
        let is_start = |at: usize| at == 0 || note[..at].ends_with([' ', '.', ',', ')']);
        let cut = note
            .char_indices()
            .map(|(at, _)| (&note[..at], &note[at..]))
            .filter(|(before, _)| is_start(before.len()))
            .filter(|(_, rest)| starts.iter().any(|s| rest.to_lowercase().starts_with(s)))
            .find_map(|(before, rest)| Some((before, rest.rsplit_once("by")?.1)));
        cut.map_or((note, None), |(before, by)| (before, Some(by)))
    }

    /// Whether a word is more than initials: "Hall", not "H.R.B" or "Doc".
    fn is_long(word: &str) -> bool {
        word.chars().count() > 3 && !word.contains('.')
    }

    /// One name without rank and degree. A person completes it.
    fn credit(note: &str, role: CreditRole) -> Option<Credit> {
        let mut name = note.trim();
        // "Bishop Hall. C. A.D. 1597" and "William Austin. C. A.D. 1630".
        if let Some((who, _)) = name.split_once(" C. A") {
            name = who.trim_end_matches('.');
        }
        for rank in ["the ", "Rev. ", "Ven. ", "Sir ", "Dr. "] {
            if let Some((start, rest)) = name.split_at_checked(rank.len())
                && start.eq_ignore_ascii_case(rank)
            {
                name = rest;
            }
        }
        // "John Stainer, M.A., Mus. Doc."
        let name = name.split(", ").next().unwrap_or(name);
        let name = name.trim_matches([' ', ',']);
        // "Traditional." but "H. R. B."
        let name = match name.strip_suffix('.') {
            Some(short) if short.rsplit(' ').next().is_some_and(Self::is_long) => short,
            _ => name,
        };
        name.contains(char::is_alphabetic).then(|| Credit {
            name: name.to_owned(),
            years: None,
            role,
        })
    }
}

/// One word that tesseract found, from its table output.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Word {
    /// The block, paragraph and line it is in.
    pub(crate) line: (u32, u32, u32),
    pub(crate) x: usize,
    pub(crate) y: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
    /// How sure tesseract is, of 100.
    pub(crate) sure: f64,
    pub(crate) text: String,
}

impl Word {
    /// The words in tesseract's table. Rows that are not words are left out.
    pub(crate) fn all(tsv: &str) -> Vec<Word> {
        tsv.lines().filter_map(Self::parse).collect()
    }

    fn parse(row: &str) -> Option<Word> {
        let cells: Vec<&str> = row.split('\t').collect();
        let [
            level,
            _,
            block,
            paragraph,
            line,
            _,
            x,
            y,
            width,
            height,
            sure,
            text,
        ] = cells[..]
        else {
            return None;
        };
        (level == "5" && !text.trim().is_empty()).then_some(())?;
        Some(Word {
            line: (
                block.parse().ok()?,
                paragraph.parse().ok()?,
                line.parse().ok()?,
            ),
            x: x.parse().ok()?,
            y: y.parse().ok()?,
            width: width.parse().ok()?,
            height: height.parse().ok()?,
            sure: sure.parse().ok()?,
            text: text.trim().to_owned(),
        })
    }

    fn middle(&self) -> f64 {
        self.y as f64 + self.height as f64 / 2.0
    }
}

/// Where the five columns of an index page are.
#[derive(Clone, PartialEq, Debug)]
pub struct Table {
    /// The first and last column of dots of each table column.
    pub columns: [(usize, usize); 5],
    /// The top of each heading. Old pages are not quite straight, and this shows
    /// by how much. The middle would not do: specks make a word's box too high.
    headings: [f64; 5],
}

impl Table {
    /// Letters are never higher, in dots; curly braces and lines are.
    pub const TALLEST_LETTER: usize = 60;
    /// The headings, in order. Only the start counts: OCR trips over the small
    /// capitals after it.
    const HEADINGS: [&'static str; 5] = ["no", "first", "source", "air", "page"];

    /// Find the table on an upright page. `tsv` is tesseract's table of the
    /// whole page.
    pub fn find(page: &Picture, tsv: &str) -> Option<Table> {
        let words = Word::all(tsv);
        let mut found = None;
        for line in words.chunk_by(|a, b| a.line == b.line) {
            let mut heads = Vec::new();
            for word in line {
                let next = Self::HEADINGS.get(heads.len());
                if next.is_some_and(|h| word.text.to_lowercase().starts_with(h)) {
                    heads.push(word);
                }
            }
            if heads.len() == Self::HEADINGS.len() {
                found = Some(heads);
                break;
            }
        }
        let heads = found?;
        let mut columns = [(0, page.width()); 5];
        for i in 0..4 {
            let line = page.upright_line(heads[i].x + heads[i].width + 5, heads[i + 1].x - 5)?;
            columns[i].1 = line.saturating_sub(6);
            columns[i + 1].0 = line + 6;
        }
        let mut headings = [0.0; 5];
        for (heading, word) in headings.iter_mut().zip(&heads) {
            *heading = word.y as f64;
        }
        Some(Table { columns, headings })
    }
}

/// One printed line of a column.
#[derive(Clone, PartialEq, Debug)]
struct PrintedLine {
    /// Its middle, from the top of its column's heading down.
    y: f64,
    text: String,
}

impl PrintedLine {
    /// The lines of a column below its heading.
    fn all(tsv: &str, heading: f64) -> Vec<PrintedLine> {
        let words = Word::all(tsv);
        let mut heights: Vec<usize> = words.iter().map(|w| w.height).collect();
        heights.sort_unstable();
        let height = heights.get(heights.len() / 2).copied().unwrap_or(0) as f64;
        let mut lines: Vec<PrintedLine> = words
            .chunk_by(|a, b| a.line == b.line)
            .filter_map(|line| Self::clean(line, heading, height))
            .filter(|line| line.y > height)
            .collect();
        lines.sort_by(|a, b| a.y.total_cmp(&b.y));
        lines
    }

    /// The text of a line without the dots that lead to the next column, and
    /// without what is left of lines and braces.
    fn clean(line: &[Word], heading: f64, height: f64) -> Option<PrintedLine> {
        let has_letters = |w: &Word| w.text.contains(char::is_alphanumeric);
        // Leading dots often read as short words: "wee", "rr".
        let is_noise = |w: &Word| !has_letters(w) || (w.sure < 50.0 && w.text.chars().count() <= 4);
        let from = line.iter().position(has_letters)?;
        let mut words: Vec<&Word> = Vec::new();
        for word in &line[from..] {
            let gap = words.last().map_or(0.0, |last| {
                word.x.saturating_sub(last.x + last.width) as f64
            });
            // The words of a line stand close together, the leading dots do not.
            if gap > 2.5 * height {
                break;
            }
            words.push(word);
        }
        while words.len() > 1 && words.last().is_some_and(|w| is_noise(w)) {
            words.pop();
        }
        let y = words.iter().map(|w| w.middle()).sum::<f64>() / words.len().max(1) as f64;
        let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        let text = text.join(" ").replace(['{', '}', '[', ']', '|', '_'], "");
        // "Nichols..." and "holy ...", but "Mus. Doc." and "by J.S....".
        let text = text.trim();
        let mut text = text.to_owned();
        if text.ends_with("..") || text.ends_with(" .") {
            text.truncate(text.trim_end_matches(['.', ' ']).len());
            if text.ends_with(char::is_uppercase) {
                text.push('.');
            }
        }
        (!text.is_empty()).then_some(PrintedLine {
            y: y - heading,
            text,
        })
    }

    /// Two printed lines as one text. A word that was cut in two is whole again.
    fn joined(lines: &[PrintedLine]) -> String {
        let mut text = String::new();
        for line in lines {
            // A curly brace often reads as a bracket at the end of a line.
            let part = line.text.trim_end_matches(['}', ' ']);
            let cut = text.strip_suffix(')').unwrap_or(&text);
            if cut.ends_with('-') && part.starts_with(char::is_lowercase) {
                text = cut[..cut.len() - 1].to_owned();
            } else if !text.is_empty() {
                text.push(' ');
            }
            text += part;
        }
        Self::without_stray_brackets(&text)
    }

    /// Take away every round bracket that has no partner.
    fn without_stray_brackets(text: &str) -> String {
        let text = text.trim();
        let mut open = Vec::new();
        let mut stray = Vec::new();
        for (at, c) in text.char_indices() {
            match c {
                '(' => open.push(at),
                ')' if open.pop().is_none() => stray.push(at),
                _ => {}
            }
        }
        // Of two that open and one that closes, the later one is the partner,
        // unless the text would then be cut in a word's middle.
        stray.extend(open);
        let kept = text.char_indices().filter(|(at, _)| !stray.contains(at));
        let kept: String = kept.map(|(_, c)| c).collect();
        kept.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Give each row its lines: lines stay in order, and the middle of a row's
    /// lines is as near as possible to the row's number, because the printer set
    /// the number at the middle.
    fn by_row(lines: &[PrintedLine], rows: &[f64]) -> Vec<Vec<PrintedLine>> {
        /// No index entry is longer.
        const MOST: usize = 4;
        /// A row without a line, or a line without a row, costs this much.
        const LOST: f64 = 100.0;
        // best[r][l]: the first r rows and l lines are done. With the way there.
        let mut best = vec![vec![(f64::INFINITY, 0, false); lines.len() + 1]; rows.len() + 1];
        best[0][0].0 = 0.0;
        for r in 0..=rows.len() {
            for l in 0..=lines.len() {
                let cost = best[r][l].0;
                if cost.is_infinite() {
                    continue;
                }
                if l < lines.len() && cost + LOST < best[r][l + 1].0 {
                    best[r][l + 1] = (cost + LOST, 1, false);
                }
                let Some(row) = rows.get(r) else { continue };
                for take in 0..=MOST.min(lines.len() - l) {
                    let middle = match &lines[l..l + take] {
                        [] => None,
                        [one] => Some(one.y),
                        [first, .., last] => Some((first.y + last.y) / 2.0),
                    };
                    let cost = cost + middle.map_or(LOST, |y| (y - row).abs());
                    if cost < best[r + 1][l + take].0 {
                        best[r + 1][l + take] = (cost, take, true);
                    }
                }
            }
        }
        let mut result = vec![Vec::new(); rows.len()];
        let (mut r, mut l) = (rows.len(), lines.len());
        while (r, l) != (0, 0) {
            let (_, take, is_row) = best[r][l];
            l -= take;
            if is_row {
                r -= 1;
                result[r] = lines[l..l + take].to_vec();
            }
        }
        result
    }
}

/// One row of the table as it was read, before its number is certain.
#[derive(Clone, PartialEq, Debug)]
struct Row {
    /// The Roman number, as read.
    mark: String,
    first_line: String,
    title: Option<String>,
    words: String,
    air: String,
    page: Option<u32>,
}

/// The whole index of a book.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BookIndex {
    /// One entry for each hymn, by number.
    pub entries: BTreeMap<u32, IndexEntry>,
    /// What needs a look, by hymn number. An entry in `index.yaml` settles it.
    pub notes: BTreeMap<u32, Vec<String>>,
    /// Rows that could not be placed.
    pub lost: Vec<String>,
    /// Pages that do not rise with the numbers, as read.
    doubtful: BTreeMap<u32, u32>,
}

impl BookIndex {
    const NO_PAGE: &'static str = "its page was not readable";

    /// Read the pages of the index. For each page: its table, and tesseract's
    /// table output of its five columns.
    pub fn read(pages: &[(Table, [String; 5])]) -> BookIndex {
        let rows = pages.iter().flat_map(|(t, columns)| Self::rows(t, columns));
        Self::numbered(rows.collect())
    }

    fn rows(table: &Table, columns: &[String; 5]) -> Vec<Row> {
        let mut lines = columns
            .iter()
            .zip(table.headings)
            .map(|(tsv, heading)| PrintedLine::all(tsv, heading));
        let marks = lines.next().unwrap_or_default();
        let rows: Vec<f64> = marks.iter().map(|m| m.y).collect();
        let mut cells = lines.map(|lines| PrintedLine::by_row(&lines, &rows).into_iter());
        let mut column = || cells.next().into_iter().flatten();
        let (mut firsts, mut words, mut airs, mut pages) = (column(), column(), column(), column());
        marks
            .into_iter()
            .map(|mark| {
                let text =
                    |cell: Option<Vec<PrintedLine>>| PrintedLine::joined(&cell.unwrap_or_default());
                let first = text(firsts.next());
                let no_brackets = |text: &str| text.replace(['(', ')'], "").trim().to_owned();
                // A bracket at the very start is what is left of a brace.
                let first = first.trim_start_matches(['(', ' ']);
                let (first_line, title) = first.split_once('(').unwrap_or((first, ""));
                let (first_line, title) = (no_brackets(first_line), no_brackets(title));
                Row {
                    mark: mark.text,
                    first_line,
                    title: (!title.is_empty()).then_some(title),
                    words: text(words.next()),
                    air: text(airs.next()),
                    page: text(pages.next()).parse().ok(),
                }
            })
            .collect()
    }

    /// The number that a mark shows, if it is readable.
    fn number(mark: &str) -> Option<u32> {
        Roman::read(mark.trim_matches(|c: char| !c.is_ascii_uppercase()))
    }

    /// Give every row its number. A number that only one row shows is right. The
    /// other rows share the numbers that are left, by likeness and by page.
    fn numbered(rows: Vec<Row>) -> BookIndex {
        let mut claims: BTreeMap<u32, Vec<Row>> = BTreeMap::new();
        let mut unsure = Vec::new();
        for row in rows {
            match Self::number(&row.mark) {
                Some(number) => claims.entry(number).or_default().push(row),
                None => unsure.push(row),
            }
        }
        let last = claims.keys().next_back().copied().unwrap_or(0);
        let mut sure = BTreeMap::new();
        for (number, mut rows) in claims {
            match rows.pop() {
                Some(row) if rows.is_empty() => {
                    sure.insert(number, row);
                }
                row => unsure.extend(rows.into_iter().chain(row)),
            }
        }
        let rising = Self::rising(&sure);
        let mut index = BookIndex::default();
        let free: Vec<u32> = (1..=last).filter(|n| !sure.contains_key(n)).collect();
        unsure.sort_by_key(|row| row.page.unwrap_or(u32::MAX));
        for (row, number) in Self::placed(unsure, &free, &rising) {
            match number {
                Some(number) => {
                    if Self::number(&row.mark) != Some(number) {
                        index.note(
                            number,
                            format!("its number reads \"{}\"; placed by its page", row.mark),
                        );
                    }
                    index.add(number, row);
                }
                None => index.lost.push(format!(
                    "the index has \"{}\" without a number",
                    row.first_line
                )),
            }
        }
        for (number, mut row) in sure {
            if !rising.contains_key(&number) {
                match row.page.take() {
                    Some(page) => {
                        index.note(number, format!("its page is not clear; it reads {page}"));
                        index.doubtful.insert(number, page);
                    }
                    None => index.note(number, Self::NO_PAGE.to_owned()),
                }
            }
            index.add(number, row);
        }
        for number in 1..=last {
            if !index.entries.contains_key(&number) {
                index.note(number, "not found in the index".to_owned());
            }
        }
        index
    }

    fn add(&mut self, number: u32, row: Row) {
        for (what, text) in [
            ("first line", &row.first_line),
            ("source of the words", &row.words),
            ("tune", &row.air),
        ] {
            if text.is_empty() {
                self.note(number, format!("no {what} was read"));
            }
        }
        let entry = IndexEntry {
            number,
            first_line: row.first_line,
            title: row.title,
            words: row.words,
            air: row.air,
            page: row.page,
        };
        self.entries.insert(number, entry);
    }

    fn note(&mut self, number: u32, note: String) {
        self.notes.entry(number).or_default().push(note);
    }

    /// The pages that rise with the numbers: the longest such run. A page
    /// outside of it was misread.
    fn rising(rows: &BTreeMap<u32, Row>) -> BTreeMap<u32, u32> {
        let pages: Vec<(u32, u32)> = rows
            .iter()
            .filter_map(|(number, row)| Some((*number, row.page?)))
            .collect();
        // For each: the length of the longest run that ends here, and its step before.
        let mut runs: Vec<(usize, Option<usize>)> = Vec::new();
        for (i, (_, page)) in pages.iter().enumerate() {
            let before = (0..i)
                .filter(|j| pages[*j].1 < *page)
                .max_by_key(|j| (runs[*j].0, Reverse(*j)));
            runs.push((before.map_or(1, |j| runs[j].0 + 1), before));
        }
        let mut at = (0..runs.len()).max_by_key(|i| (runs[*i].0, Reverse(*i)));
        let mut rising = BTreeMap::new();
        while let Some(i) = at {
            rising.insert(pages[i].0, pages[i].1);
            at = runs[i].1;
        }
        rising
    }

    /// Lay the unsure rows, in page order, beside the free numbers.
    fn placed(
        rows: Vec<Row>,
        free: &[u32],
        rising: &BTreeMap<u32, u32>,
    ) -> Vec<(Row, Option<u32>)> {
        /// A row that gets no number costs more than any bad likeness.
        const NO_NUMBER: usize = 100;
        /// So does a page that lies outside of its neighbours' pages.
        const WRONG_PAGE: usize = 20;
        let cost = |row: &Row, number: u32| {
            let before = rising.range(..number).next_back().map_or(0, |(_, p)| *p);
            let after = rising.range(number..).next().map_or(u32::MAX, |(_, p)| *p);
            let fits = row.page.is_none_or(|p| before < p && p < after);
            let likeness = Self::distance(&row.mark, &Roman::write(number));
            likeness + if fits { 0 } else { WRONG_PAGE }
        };
        // best[r][n]: the least cost of the first r rows with the first n numbers.
        let mut best = vec![vec![0usize; free.len() + 1]; rows.len() + 1];
        for r in 1..=rows.len() {
            best[r][0] = r * NO_NUMBER;
            for n in 1..=free.len() {
                best[r][n] = (best[r - 1][n - 1] + cost(&rows[r - 1], free[n - 1]))
                    .min(best[r][n - 1])
                    .min(best[r - 1][n] + NO_NUMBER);
            }
        }
        let mut numbers = vec![None; rows.len()];
        let (mut r, mut n) = (rows.len(), free.len());
        while r > 0 {
            if n > 0 && best[r][n] == best[r][n - 1] {
                n -= 1;
            } else if n > 0 && best[r][n] == best[r - 1][n - 1] + cost(&rows[r - 1], free[n - 1]) {
                (r, n) = (r - 1, n - 1);
                numbers[r] = Some(free[n]);
            } else {
                r -= 1;
            }
        }
        rows.into_iter().zip(numbers).collect()
    }

    /// How many letters must change to make one mark into the other.
    fn distance(read: &str, roman: &str) -> usize {
        let read: Vec<char> = read.chars().filter(|c| c.is_alphanumeric()).collect();
        let mut row: Vec<usize> = (0..=read.len()).collect();
        for (i, c) in roman.chars().enumerate() {
            let mut corner = row[0];
            row[0] = i + 1;
            for (j, r) in read.iter().enumerate() {
                let change = corner + usize::from(!r.eq_ignore_ascii_case(&c));
                corner = row[j + 1];
                row[j + 1] = change.min(row[j] + 1).min(corner + 1);
            }
        }
        row[read.len()]
    }

    /// Put the corrections made by hand in place of what was read.
    pub fn correct(&mut self, corrections: Vec<IndexEntry>) {
        for entry in corrections {
            self.notes.remove(&entry.number);
            self.doubtful.remove(&entry.number);
            self.entries.insert(entry.number, entry);
        }
    }

    /// Compare the index with the pages where the hymns were found. The printed
    /// page and the page of the scan are always the same number apart, so three
    /// or more hymns that agree show up a wrong one. Its page is then put right.
    pub fn check(&mut self, segments: &[Segment]) {
        let mut apart: BTreeMap<u32, usize> = BTreeMap::new();
        for segment in segments {
            let page = self.entries.get(&segment.number).and_then(|e| e.page);
            // A page in doubt may be right after all, so it counts too.
            let page = page.or(self.doubtful.get(&segment.number).copied());
            if let Some(apart_by) = page.and_then(|page| segment.first.checked_sub(page)) {
                *apart.entry(apart_by).or_default() += 1;
            }
        }
        let common = apart.into_iter().max_by_key(|(_, votes)| *votes);
        let Some((common, 3..)) = common else { return };
        for segment in segments {
            let Some(entry) = self.entries.get_mut(&segment.number) else {
                continue;
            };
            let expected = segment.first.checked_sub(common);
            if entry.page == expected {
                continue;
            }
            let said = entry.page.or(self.doubtful.remove(&segment.number));
            entry.page = expected;
            // The page is known now. Only a page that says otherwise needs a look.
            if let Some(notes) = self.notes.get_mut(&segment.number) {
                notes.retain(|note| !note.starts_with("its page"));
            }
            if let (Some(said), Some(expected)) = (said, expected.filter(|e| said != Some(*e))) {
                self.note(
                    segment.number,
                    format!("the index says page {said}, but the hymn is on page {expected}"),
                );
            }
        }
    }

    /// The index in the form of an `index.yaml` file.
    ///
    /// # Errors
    ///
    /// The entries cannot be written as YAML.
    pub fn to_yaml(&self) -> Result<String, IngestError> {
        let entries: Vec<&IndexEntry> = self.entries.values().collect();
        serde_yaml_ng::to_string(&entries).map_err(Self::syntax)
    }

    /// Read the corrections in `index.yaml` next to the manifest. No file means
    /// no corrections.
    ///
    /// # Errors
    ///
    /// The file cannot be read or is not such a list.
    pub fn corrections(manifest_dir: &Path) -> Result<Vec<IndexEntry>, IngestError> {
        let path = manifest_dir.join("index.yaml");
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_yaml_ng::from_str(&text).map_err(Self::syntax),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(source) => Err(IngestError::Io { path, source }),
        }
    }

    fn syntax(e: serde_yaml_ng::Error) -> IngestError {
        IngestError::ManifestSyntax {
            message: format!("index.yaml: {e}"),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct Fixture;

    impl Fixture {
        /// Tesseract's table for printed lines: the top of each, and its words with
        /// the place where each starts.
        pub(crate) fn tsv(lines: &[(usize, &[(usize, &str)])]) -> String {
            let mut tsv = String::from("level\tpage_num\tblock_num\n4\t1\t1\t1\t1\t0\t0\n");
            for (n, (y, words)) in lines.iter().enumerate() {
                for (x, word) in *words {
                    // "wee?" is a word that tesseract is not sure of.
                    let (text, sure) = match word.strip_suffix('?') {
                        Some(text) => (text, 30),
                        None => (*word, 95),
                    };
                    let width = text.chars().count() * 10;
                    tsv += &format!("5\t1\t1\t1\t{n}\t1\t{x}\t{y}\t{width}\t30\t{sure}\t{text}\n");
                }
            }
            tsv
        }

        fn line(y: f64, text: &str) -> PrintedLine {
            PrintedLine {
                y,
                text: text.to_owned(),
            }
        }

        fn row(mark: &str, page: Option<u32>) -> Row {
            Row {
                mark: mark.to_owned(),
                first_line: format!("First of {mark}"),
                title: None,
                words: "Traditional".to_owned(),
                air: "Traditional".to_owned(),
                page,
            }
        }

        fn entry(words: &str, air: &str) -> IndexEntry {
            IndexEntry {
                number: 70,
                first_line: "Immortal Babe".to_owned(),
                title: None,
                words: words.to_owned(),
                air: air.to_owned(),
                page: Some(180),
            }
        }

        fn segment(number: u32, first: u32) -> Segment {
            Segment {
                number,
                title: String::new(),
                first,
                last: first,
            }
        }

        fn names(credits: &[Credit]) -> Vec<(CreditRole, &str)> {
            credits.iter().map(|c| (c.role, c.name.as_str())).collect()
        }

        fn pages(index: &BookIndex) -> Vec<(u32, Option<u32>)> {
            index.entries.values().map(|e| (e.number, e.page)).collect()
        }
    }

    #[test]
    fn index_entry_place_is_in_the_corpus_form() {
        let mut entry = Fixture::entry("", "");
        assert_eq!(entry.place(), "No. LXX, p. 180");
        entry.page = None;
        assert_eq!(entry.place(), "No. LXX");
    }

    #[test]
    fn index_entry_word_credits_name_authors_and_translators() {
        use CreditRole::{Author, Translator};
        for (note, expected) in [
            ("Traditional", &[(Author, "Traditional")][..]),
            ("Bishop Hall. C. A.D. 1597", &[(Author, "Bishop Hall")]),
            ("The Rev. Dr. Neale", &[(Author, "Neale")]),
            ("Harleian MS.", &[(Author, "Harleian MS.")]),
            (
                "Robert Southwell, S. J., ob. A.D. 1595",
                &[(Author, "Robert Southwell")],
            ),
            (
                "Translated from the Latin by the Rev. H. R. Bramley",
                &[(Translator, "H. R. Bramley")],
            ),
            (
                "Martin Luther. Translation by H.R.B., based on an old Scottish version",
                &[(Author, "Martin Luther"), (Translator, "H.R.B.")],
            ),
            ("", &[]),
        ] {
            let credits = Fixture::entry(note, "").word_credits();
            assert_eq!(Fixture::names(&credits), expected, "{note}");
        }
    }

    #[test]
    fn index_entry_air_credits_name_composers_and_arrangers() {
        use CreditRole::{Arranger, Composer};
        for (note, expected) in [
            ("J. Barnby", &[(Composer, "J. Barnby")][..]),
            (
                "The Rev. Sir Fred. A. G. Ouseley, Bart.",
                &[(Composer, "Fred. A. G. Ouseley")],
            ),
            (
                "Ancient Melody. Harmonizedby J.S.",
                &[(Composer, "Ancient Melody"), (Arranger, "J.S.")],
            ),
            (
                "Ancient Melody. Adapted and harmonized by J. S.",
                &[(Composer, "Ancient Melody"), (Arranger, "J. S.")],
            ),
            (
                "Traditional(Devonshire). Har.by J.S.",
                &[(Composer, "Traditional(Devonshire)"), (Arranger, "J.S.")],
            ),
        ] {
            let credits = Fixture::entry("", note).air_credits();
            assert_eq!(Fixture::names(&credits), expected, "{note}");
        }
    }

    #[test]
    fn printed_line_all_drops_the_heading_the_leading_dots_and_braces() {
        let tsv = Fixture::tsv(&[
            (100, &[(300, "First"), (360, "LINE.")]),
            (200, &[(10, "Jesu,"), (70, "hail!"), (130, "...")]),
            (250, &[(10, "{"), (30, "Traditional"), (240, "wee")]),
            (300, &[(10, "Mus."), (60, "Doc."), (110, "ae?")]),
            (350, &[(10, "|"), (30, "ians?"), (90, "sing")]),
            (400, &[(10, "harmonized"), (120, "by"), (150, "J.S....")]),
            (450, &[(10, "|")]),
        ]);
        let lines = PrintedLine::all(&tsv, 95.0);
        let texts: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Jesu, hail!",
                "Traditional",
                "Mus. Doc.",
                "ians sing",
                "harmonized by J.S."
            ]
        );
        assert_eq!(lines[0].y, 120.0);
    }

    #[test]
    fn printed_line_joined_makes_cut_words_whole() {
        let joined = |parts: &[&str]| {
            let lines: Vec<_> = parts.iter().map(|p| Fixture::line(0.0, p)).collect();
            PrintedLine::joined(&lines)
        };
        assert_eq!(
            joined(&["wondering chil-)", "dren (Legends)"]),
            "wondering children (Legends)"
        );
        assert_eq!(joined(&["Stoke-upon-", "Tern"]), "Stoke-upon- Tern");
        assert_eq!(
            joined(&["As it fell (Dives)", "and Lazarus)"]),
            "As it fell (Dives) and Lazarus"
        );
        assert_eq!(joined(&["The first", "had"]), "The first had");
        assert_eq!(joined(&[]), "");
    }

    #[test]
    fn printed_line_by_row_uses_the_middle_of_each_group() {
        // One line at 100, three around 220, one at 340; the first of the three is
        // as near to 100 as to 220.
        let lines = [100.0, 160.0, 220.0, 280.0, 340.0].map(|y| Fixture::line(y, "x"));
        let groups = PrintedLine::by_row(&lines, &[100.0, 220.0, 340.0]);
        let sizes: Vec<_> = groups.iter().map(Vec::len).collect();
        assert_eq!(sizes, [1, 3, 1]);
        // No line is dropped, even when one alone would lie nearer.
        let groups = PrintedLine::by_row(&lines[..2], &[102.0]);
        assert_eq!(groups[0].len(), 2);
        // A row whose line was not read stays empty and takes no other.
        let groups = PrintedLine::by_row(&lines[..1], &[100.0, 300.0]);
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(
            PrintedLine::by_row(&lines, &[]),
            Vec::<Vec<PrintedLine>>::new()
        );
    }

    #[test]
    fn book_index_numbered_shares_out_a_number_read_twice() {
        let index = BookIndex::numbered(vec![
            Fixture::row("LVI.", Some(132)),
            Fixture::row("LVIII.", Some(134)),
            Fixture::row("LVI.", Some(130)),
            Fixture::row("LV.", Some(124)),
            Fixture::row("LTX,", Some(136)),
            Fixture::row("LX.", Some(138)),
        ]);
        let pages: Vec<_> = Fixture::pages(&index);
        assert_eq!(
            pages,
            [
                (55, Some(124)),
                (56, Some(130)),
                (57, Some(132)),
                (58, Some(134)),
                (59, Some(136)),
                (60, Some(138))
            ]
        );
        assert!(!index.notes.contains_key(&56));
        assert_eq!(
            index.notes[&57],
            ["its number reads \"LVI.\"; placed by its page"]
        );
        assert_eq!(
            index.notes[&59],
            ["its number reads \"LTX,\"; placed by its page"]
        );
        assert_eq!(index.notes[&1], ["not found in the index"]);
        assert!(index.lost.is_empty());
    }

    #[test]
    fn book_index_numbered_says_which_row_has_no_place() {
        let index = BookIndex::numbered(vec![
            Fixture::row("I.", Some(2)),
            Fixture::row("II.", Some(4)),
            Fixture::row("=", None),
        ]);
        assert_eq!(index.entries.len(), 2);
        assert_eq!(
            index.lost,
            ["the index has \"First of =\" without a number"]
        );
    }

    #[test]
    fn book_index_check_finds_the_page_that_is_wrong() {
        let rows = [
            ("I.", 2),
            ("II.", 4),
            ("III.", 6),
            ("IV.", 80),
            ("V.", 10),
            ("VI.", 12),
        ];
        let rows = rows.map(|(mark, page)| Fixture::row(mark, Some(page)));
        let mut index = BookIndex::numbered(rows.to_vec());
        assert_eq!(Fixture::pages(&index)[3], (4, None));
        assert_eq!(index.notes[&4], ["its page is not clear; it reads 80"]);
        let segments: Vec<_> = (1..=6).map(|n| Fixture::segment(n, 6 + 2 * n)).collect();
        // Two hymns are too few to know how far the pages are apart.
        let before = index.clone();
        index.check(&segments[2..4]);
        assert_eq!(index, before);
        index.check(&segments);
        assert_eq!(Fixture::pages(&index)[3], (4, Some(8)));
        assert_eq!(
            index.notes[&4],
            ["the index says page 80, but the hymn is on page 8"]
        );
    }

    #[test]
    fn book_index_check_settles_a_right_page_that_was_in_doubt() {
        // Two pages changed places in print; the page between them is right.
        let rows = [("I.", 2), ("II.", 8), ("III.", 6), ("IV.", 4), ("V.", 10)];
        let rows = rows.map(|(mark, page)| Fixture::row(mark, Some(page)));
        let mut index = BookIndex::numbered(rows.to_vec());
        let segments: Vec<_> = (1..=5).map(|n| Fixture::segment(n, 6 + 2 * n)).collect();
        index.check(&segments);
        assert!(
            index.notes.get(&3).is_none_or(Vec::is_empty),
            "{:?}",
            index.notes
        );
        for number in [2, 4] {
            assert_eq!(index.notes[&number].len(), 1, "{:?}", index.notes);
            assert!(index.notes[&number][0].starts_with("the index says page"));
        }
        assert_eq!(Fixture::pages(&index)[2], (3, Some(6)));
    }

    #[test]
    fn book_index_correct_puts_the_entry_in_place_and_settles_its_notes() {
        let mut index = BookIndex::numbered(vec![Fixture::row("LXX.", None)]);
        assert!(index.notes.contains_key(&70));
        let entry = Fixture::entry("Bishop Hall", "Traditional");
        index.correct(vec![entry.clone()]);
        assert_eq!(index.entries[&70], entry);
        assert!(!index.notes.contains_key(&70));
    }

    #[test]
    fn book_index_to_yaml_is_read_back_as_a_correction() {
        let mut index = BookIndex::default();
        let entry = Fixture::entry("Bishop Hall", "Traditional");
        index.correct(vec![entry.clone()]);
        let dir = std::env::temp_dir().join(format!("hymn-ingest-index-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(BookIndex::corrections(&dir).unwrap(), []);
        std::fs::write(dir.join("index.yaml"), index.to_yaml().unwrap()).unwrap();
        let read = BookIndex::corrections(&dir);
        std::fs::write(dir.join("index.yaml"), "- {number: 1}").unwrap();
        let bad = BookIndex::corrections(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read.unwrap(), [entry]);
        assert!(bad.unwrap_err().to_string().contains("index.yaml"));
    }
}
