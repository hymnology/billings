//! Parsing LilyPond's `stderr` into located diagnostics. Best-effort: lines
//! that don't match the `file.ly:line:col: severity: message` shape are left in
//! the caller's `raw_stderr`, never swallowed.

/// How serious a diagnostic is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    /// A hard error (compilation failed).
    Error,
    /// A warning (compilation may still succeed).
    Warning,
    /// Anything else LilyPond labelled (e.g. "programming error").
    Other,
}

/// One located message from LilyPond, tied to a line (and often a column) of
/// the source it was handed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diagnostic {
    /// 1-based source line.
    pub line: usize,
    /// 1-based source column, when LilyPond reported one.
    pub col: Option<usize>,
    /// The severity label.
    pub severity: Severity,
    /// The human-readable message.
    pub message: String,
}

impl Severity {
    /// Classify LilyPond's severity label.
    fn of(word: &str) -> Severity {
        match word.trim() {
            "error" => Severity::Error,
            "warning" => Severity::Warning,
            _ => Severity::Other,
        }
    }
}

impl Diagnostic {
    /// Parse one line, if it carries a `…​.ly:LINE[:COL]: SEVERITY: MESSAGE` locus.
    fn parse_line(line: &str) -> Option<Diagnostic> {
        let after = &line[line.find(".ly:")? + ".ly:".len()..];
        // "LINE:COL: severity: message"  or  "LINE: severity: message"
        let mut segs = after.splitn(3, ": ");
        let locus = segs.next()?; // "12:5" or "12"
        let severity = Severity::of(segs.next()?);
        let message = segs.next().unwrap_or("").trim().to_owned();

        let mut nums = locus.split(':');
        let line_no: usize = nums.next()?.trim().parse().ok()?;
        let col: Option<usize> = nums.next().and_then(|c| c.trim().parse().ok());

        Some(Diagnostic {
            line: line_no,
            col,
            severity,
            message,
        })
    }

    /// Extract every located diagnostic from a LilyPond `stderr` blob, in order.
    pub fn parse(stderr: &str) -> Vec<Diagnostic> {
        stderr.lines().filter_map(Self::parse_line).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_error_with_line_and_column() {
        let d = Diagnostic::parse_line("amazing.ly:12:5: error: unexpected note").unwrap();
        assert_eq!(
            d,
            Diagnostic {
                line: 12,
                col: Some(5),
                severity: Severity::Error,
                message: "unexpected note".to_owned(),
            }
        );
    }

    #[test]
    fn parses_warning_without_a_column() {
        let d = Diagnostic::parse_line("/tmp/x/hymn.ly:3: warning: barcheck failed").unwrap();
        assert_eq!(d.line, 3);
        assert_eq!(d.col, None);
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.message, "barcheck failed");
    }

    #[test]
    fn ignores_lines_without_a_locus() {
        assert!(Diagnostic::parse_line("Processing `hymn.ly'").is_none());
        assert!(Diagnostic::parse_line("GNU LilyPond 2.24.0").is_none());
    }

    #[test]
    fn message_keeps_interior_colons() {
        let d = Diagnostic::parse_line("h.ly:1:1: error: expected: something").unwrap();
        assert_eq!(d.message, "expected: something");
    }

    #[test]
    fn parse_collects_only_diagnostic_lines() {
        let stderr = "Processing `h.ly'\nh.ly:2:1: error: boom\nnoise\nh.ly:4: warning: hmm\n";
        let ds = Diagnostic::parse(stderr);
        assert_eq!(ds.len(), 2);
        assert_eq!(ds[0].severity, Severity::Error);
        assert_eq!(ds[1].severity, Severity::Warning);
    }
}
