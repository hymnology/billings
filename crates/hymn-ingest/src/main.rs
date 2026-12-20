//! `hymn-ingest` command line.
//!
//! ```text
//! hymn-ingest inventory <manifest.yaml>
//! ```
//!
//! Exit codes: 0 the scan matches its manifest; 1 it does not; 2 the command
//! could not run (bad arguments, bad manifest, missing tool, unreadable file).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hymn_ingest::{HymnalManifest, Inventory};

/// A parsed command line.
enum Cli {
    Inventory { manifest: PathBuf },
}

impl Cli {
    const USAGE: &'static str = "usage: hymn-ingest inventory <manifest.yaml>";

    fn parse(args: &[String]) -> Result<Cli, String> {
        match args {
            [cmd, manifest] if cmd == "inventory" => Ok(Cli::Inventory {
                manifest: PathBuf::from(manifest),
            }),
            _ => Err(Self::USAGE.to_owned()),
        }
    }

    fn run(self) -> Result<bool, hymn_ingest::IngestError> {
        match self {
            Cli::Inventory { manifest } => {
                let m = HymnalManifest::load(&manifest)?;
                let dir = manifest.parent().unwrap_or(Path::new("."));
                let report = Inventory::take(&m, dir)?;
                println!("{} — {} ({})", m.slug.as_str(), m.title, m.year);
                println!("  scan:   {}", m.scan_path(dir).display());
                println!("  pages:  {}", report.facts.pages);
                println!("  sha256: {}", report.facts.sha256);
                for mismatch in &report.mismatches {
                    println!("  MISMATCH: {mismatch}");
                }
                if report.is_clean() {
                    println!("  ok: scan matches the manifest");
                }
                Ok(report.is_clean())
            }
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match Cli::parse(&args) {
        Ok(cli) => cli,
        Err(usage) => {
            eprintln!("{usage}");
            return ExitCode::from(2);
        }
    };
    match cli.run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        fn args(v: &[&str]) -> Vec<String> {
            v.iter().map(|s| s.to_string()).collect()
        }
    }

    #[test]
    fn parses_the_inventory_command() {
        assert!(matches!(
            Cli::parse(&Fixture::args(&["inventory", "m.yaml"])),
            Ok(Cli::Inventory { .. })
        ));
    }

    #[test]
    fn refuses_anything_else_with_usage() {
        for bad in [&[][..], &["inventory"][..], &["run", "m.yaml"][..]] {
            assert_eq!(
                Cli::parse(&Fixture::args(bad)).err().as_deref(),
                Some(Cli::USAGE)
            );
        }
    }
}
