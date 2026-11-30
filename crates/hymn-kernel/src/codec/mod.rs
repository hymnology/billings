//! # `codec` — the YAML seam (EPIC-04, `feature = "codec-yaml"`)
//!
//! The corpus is **files first**: human-authored, git-diffable YAML. This
//! module gives every aggregate a `from_str`/`to_string` pair without breaking
//! a single purity invariant:
//!
//! - functions take `&str` and return `String` — never a path;
//! - the format crate's error type never crosses the public API — the opaque
//!   [`CodecError`] owns the seam;
//! - `default = []` survives — this whole module is behind `codec-yaml`.
//!
//! serde derives live only on the [`form`] schema structs, never on the domain
//! aggregates, so the kernel stays independent of its own authoring format.

pub(crate) mod form;
pub(crate) mod tokens;
pub mod yaml;

pub use yaml::Yaml;

use core::fmt;

/// An error from the YAML seam — parsing, schema conversion, or emission.
/// Deliberately **opaque**: the concrete format crate's error type is boxed
/// inside and never named in the public API (domain-kernel invariant §2).
pub struct CodecError {
    message: String,
    location: Option<(usize, usize)>,
}

impl CodecError {
    /// Build from a human-readable message with no known location (schema
    /// conversion, token grammar).
    pub(crate) fn message(message: impl Into<String>) -> CodecError {
        CodecError {
            message: message.into(),
            location: None,
        }
    }

    /// Best-effort `(line, column)` for authoring diagnostics, 1-based, when the
    /// underlying parser reported one.
    pub fn location(&self) -> Option<(usize, usize)> {
        self.location
    }
}

impl From<serde_yaml_ng::Error> for CodecError {
    /// The single place the format crate's error type may appear — the adapter
    /// seam that boxes it away (invariant §2).
    fn from(err: serde_yaml_ng::Error) -> CodecError {
        let location = err.location().map(|l| (l.line(), l.column()));
        CodecError {
            message: err.to_string(),
            location,
        }
    }
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.location {
            Some((line, col)) => write!(f, "{} (at line {line}, column {col})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl fmt::Debug for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodecError")
            .field("message", &self.message)
            .field("location", &self.location)
            .finish()
    }
}

impl core::error::Error for CodecError {}
