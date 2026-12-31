//! Print the words of one hymn from `corpus/texts/`, laid out for reading.
//!
//! ```text
//! cargo run -p hymn-render --example print_text -- <text-slug>
//! ```
//!
//! With no slug, or an unknown one, it lists the slugs there are and fails.

use std::path::Path;
use std::process::ExitCode;

use hymn_kernel::codec::Yaml;

/// The folder of hymn texts, one `<slug>.yaml` each.
struct TextFolder;

impl TextFolder {
    const PATH: &'static str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/texts");

    /// Every slug in the folder, sorted.
    fn slugs() -> Result<Vec<String>, String> {
        let mut slugs = Vec::new();
        for entry in std::fs::read_dir(Self::PATH).map_err(|e| format!("{}: {e}", Self::PATH))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|ext| ext == "yaml") {
                slugs.extend(path.file_stem().map(|s| s.to_string_lossy().into_owned()));
            }
        }
        slugs.sort();
        Ok(slugs)
    }

    /// The page for `slug`, or a message that says what to type instead.
    fn page(slug: &str) -> Result<String, String> {
        let slugs = Self::slugs()?;
        if !slugs.iter().any(|s| s == slug) {
            let problem = if slug.is_empty() {
                "Which hymn?".to_owned()
            } else {
                format!("No hymn named '{slug}'.")
            };
            return Err(format!(
                "{problem} Pick one of these:\n  {}",
                slugs.join("\n  ")
            ));
        }
        let path = Path::new(Self::PATH).join(format!("{slug}.yaml"));
        let yaml =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let text = Yaml::text_from_str(&yaml).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(text.plain_text())
    }
}

fn main() -> ExitCode {
    let slug = std::env::args().nth(1).unwrap_or_default();
    match TextFolder::page(&slug) {
        Ok(page) => {
            print!("{page}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
