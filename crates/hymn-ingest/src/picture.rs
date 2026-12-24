//! A gray picture of a page: turn it, cut it, clean it.
//!
//! The file form is PGM (`P5`), which poppler writes and tesseract reads. It is
//! a short header and one byte for each dot, so no image library is needed.

use std::path::Path;

use crate::error::IngestError;

/// How a page must be turned to stand upright.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Turn {
    /// It stands upright already.
    #[default]
    None,
    /// A quarter to the right.
    Right,
    /// A quarter to the left.
    Left,
}

/// A gray picture. 0 is black, 255 is white.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picture {
    width: usize,
    height: usize,
    dots: Vec<u8>,
}

impl Picture {
    /// A dot darker than this is ink.
    const INK: u8 = 130;
    const WHITE: u8 = 255;

    /// Read a PGM file.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or it is not a gray picture of 8 bits.
    pub fn load(path: &Path) -> Result<Picture, IngestError> {
        let bytes = std::fs::read(path).map_err(|source| IngestError::Io {
            path: path.to_owned(),
            source,
        })?;
        Self::from_pgm(&bytes).ok_or_else(|| IngestError::Io {
            path: path.to_owned(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, "not a gray PGM picture"),
        })
    }

    /// Write a PGM file.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), IngestError> {
        std::fs::write(path, self.to_pgm()).map_err(|source| IngestError::Io {
            path: path.to_owned(),
            source,
        })
    }

    /// How many dots it is wide.
    pub fn width(&self) -> usize {
        self.width
    }

    fn from_pgm(bytes: &[u8]) -> Option<Picture> {
        // Four words, and exactly one space or newline after the last.
        let mut at = 0;
        let mut word = || {
            while bytes.get(at)?.is_ascii_whitespace() {
                at += 1;
            }
            let start = at;
            while !bytes.get(at)?.is_ascii_whitespace() {
                at += 1;
            }
            std::str::from_utf8(&bytes[start..at]).ok()
        };
        let magic = word()?;
        let (width, height) = (word()?.parse().ok()?, word()?.parse().ok()?);
        let deepest = word()?;
        let dots = bytes.get(at + 1..)?;
        let size = usize::checked_mul(width, height)?;
        (magic == "P5" && deepest == "255" && size > 0 && dots.len() == size).then(|| Picture {
            width,
            height,
            dots: dots.to_vec(),
        })
    }

    fn to_pgm(&self) -> Vec<u8> {
        let mut bytes = format!("P5\n{} {}\n255\n", self.width, self.height).into_bytes();
        bytes.extend_from_slice(&self.dots);
        bytes
    }

    /// The picture, turned.
    pub fn turned(&self, turn: Turn) -> Picture {
        let (w, h) = (self.width, self.height);
        let dot = |x: usize, y: usize| self.dots[y * w + x];
        let dots = match turn {
            Turn::None => return self.clone(),
            Turn::Right => (0..w)
                .flat_map(|x| (0..h).rev().map(move |y| dot(x, y)))
                .collect(),
            Turn::Left => (0..w)
                .rev()
                .flat_map(|x| (0..h).map(move |y| dot(x, y)))
                .collect(),
        };
        Picture {
            width: h,
            height: w,
            dots,
        }
    }

    /// The part from the column of dots `from` up to, not including, `to`.
    pub fn strip(&self, from: usize, to: usize) -> Picture {
        let to = to.clamp(1, self.width);
        let from = from.min(to - 1);
        let rows = self.dots.chunks_exact(self.width);
        Picture {
            width: to - from,
            height: self.height,
            dots: rows.flat_map(|row| &row[from..to]).copied().collect(),
        }
    }

    /// Where the darkest upright line is between two columns of dots. Old print
    /// slants a little, so seven columns count together.
    pub fn upright_line(&self, from: usize, to: usize) -> Option<usize> {
        let ink: Vec<usize> = (0..self.width)
            .map(|x| {
                let column = self.dots[x..].iter().step_by(self.width);
                column.filter(|dot| **dot < Self::INK).count()
            })
            .collect();
        let around = |x: usize| -> usize {
            let near = x.saturating_sub(3)..(x + 4).min(self.width);
            ink[near].iter().sum()
        };
        (from..to.min(self.width))
            .max_by_key(|x| (around(*x), std::cmp::Reverse(*x)))
            .filter(|x| around(*x) > 0)
    }

    /// The picture without every connected shape that is higher than `limit`:
    /// lines and curly braces go, letters stay.
    pub fn without_tall_shapes(&self, limit: usize) -> Picture {
        let (w, h) = (self.width, self.height);
        let mut dots = self.dots.clone();
        let mut seen = vec![false; dots.len()];
        let mut shape = Vec::new();
        for start in 0..dots.len() {
            if seen[start] || self.dots[start] >= Self::INK {
                continue;
            }
            shape.clear();
            shape.push(start);
            seen[start] = true;
            let mut next = 0;
            while let Some(&at) = shape.get(next) {
                next += 1;
                let (x, y) = (at % w, at / w);
                for ny in y.saturating_sub(1)..(y + 2).min(h) {
                    for nx in x.saturating_sub(1)..(x + 2).min(w) {
                        let near = ny * w + nx;
                        if !seen[near] && self.dots[near] < Self::INK {
                            seen[near] = true;
                            shape.push(near);
                        }
                    }
                }
            }
            let rows = shape.iter().map(|at| at / w);
            let (top, bottom) = rows.fold((h, 0), |(a, b), y| (a.min(y), b.max(y)));
            if bottom + 1 - top <= limit {
                continue;
            }
            // Its gray edge goes too, or a ghost of it stays.
            for at in &shape {
                let (x, y) = (at % w, at / w);
                for ny in y.saturating_sub(2)..(y + 3).min(h) {
                    dots[ny * w + x.saturating_sub(2)..ny * w + (x + 3).min(w)].fill(Self::WHITE);
                }
            }
        }
        Picture {
            width: w,
            height: h,
            dots,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct Drawing;

    impl Drawing {
        /// `#` is ink, everything else is paper.
        pub(crate) fn of(rows: &[&str]) -> Picture {
            Picture {
                width: rows[0].len(),
                height: rows.len(),
                dots: rows
                    .iter()
                    .flat_map(|r| r.bytes().map(|b| if b == b'#' { 0 } else { 255 }))
                    .collect(),
            }
        }
    }

    #[test]
    fn pgm_is_read_back_as_written() {
        let picture = Drawing::of(&["#..", "..#"]);
        assert_eq!(Picture::from_pgm(&picture.to_pgm()), Some(picture));
        // A first dot that looks like a space is a dot.
        let spaces = b"P5 2 1 255\n  ";
        assert_eq!(Picture::from_pgm(spaces).unwrap().dots, b"  ");
        for bad in [
            &b"P6 1 1 255\nx"[..],
            b"P5 2 2 255\nx",
            b"P5 0 0 255\n",
            b"",
        ] {
            assert_eq!(Picture::from_pgm(bad), None);
        }
    }

    #[test]
    fn turned_moves_the_corner() {
        let picture = Drawing::of(&["#..", "..."]);
        assert_eq!(
            picture.turned(Turn::Right),
            Drawing::of(&[".#", "..", ".."])
        );
        assert_eq!(picture.turned(Turn::Left), Drawing::of(&["..", "..", "#."]));
        assert_eq!(picture.turned(Turn::None), picture);
        assert_eq!(picture.turned(Turn::Right).turned(Turn::Left), picture);
    }

    #[test]
    fn strip_keeps_only_its_columns() {
        let picture = Drawing::of(&["#..#", ".##."]);
        assert_eq!(picture.strip(1, 3), Drawing::of(&["..", "##"]));
        assert_eq!(picture.strip(3, 99), Drawing::of(&["#", "."]));
        assert_eq!(picture.strip(9, 2).width(), 1);
    }

    #[test]
    fn upright_line_finds_a_slanted_line() {
        let row = |x: usize| {
            let mut row = vec!['.'; 40];
            row[x] = '#';
            row.into_iter().collect::<String>()
        };
        let rows: Vec<String> = [20, 20, 21, 21, 22, 22].map(row).to_vec();
        let mut rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        // Letters elsewhere are not a line.
        rows.push("..####..................................");
        let picture = Drawing::of(&rows);
        let line = picture.upright_line(10, 35).unwrap();
        assert!((18..=23).contains(&line), "{line}");
        assert_eq!(picture.upright_line(30, 40), None);
    }

    #[test]
    fn without_tall_shapes_removes_a_brace_and_keeps_letters() {
        let picture = Drawing::of(&["#.......", ".#....##", "#.....##", ".#......"]);
        assert_eq!(
            picture.without_tall_shapes(3),
            Drawing::of(&["........", "......##", "......##", "........"])
        );
        assert_eq!(picture.without_tall_shapes(4), picture);
    }
}
