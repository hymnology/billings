//! Roman numbers, as hymnals print them.

/// Reads and writes Roman numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Roman;

impl Roman {
    const DIGITS: [(u32, &'static str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];

    /// `70` becomes `"LXX"`. Zero has no Roman number and gives an empty string.
    pub fn write(mut number: u32) -> String {
        let mut roman = String::new();
        for (value, digits) in Self::DIGITS {
            while number >= value {
                roman += digits;
                number -= value;
            }
        }
        roman
    }

    /// `"LXX"` becomes `70`. Only the usual spelling counts: `"IIX"` is `None`.
    pub fn read(roman: &str) -> Option<u32> {
        let mut rest = roman;
        let mut number = 0u32;
        for (value, digits) in Self::DIGITS {
            while let Some(after) = rest.strip_prefix(digits) {
                number = number.checked_add(value)?;
                rest = after;
            }
        }
        (rest.is_empty() && number > 0 && Self::write(number) == roman).then_some(number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_read_gives_the_number_back() {
        for number in 1..=400 {
            assert_eq!(Roman::read(&Roman::write(number)), Some(number));
        }
        assert_eq!(Roman::write(44), "XLIV");
        assert_eq!(Roman::write(0), "");
    }

    #[test]
    fn read_refuses_other_spellings() {
        for bad in ["", "IIX", "IIII", "VX", "Lxvun", "12", "xl"] {
            assert_eq!(Roman::read(bad), None, "{bad}");
        }
    }
}
