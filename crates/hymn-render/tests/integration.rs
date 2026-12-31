//! Integration tests that actually run `lilypond`. When the binary is absent
//! they **skip loudly** (print a named reason and pass) rather than fail or go
//! silently green.

use std::path::PathBuf;

use hymn_kernel::engrave::{EngraveOptions, Lily, LilySource};
use hymn_kernel::hymn::{Hymn, HymnId, PairingPolicy};
use hymn_render::{Formats, Lilypond, RenderError, RenderRequest, Severity};

const TEXT: &str = include_str!("../../../corpus/texts/amazing-grace.yaml");
const TUNE: &str = include_str!("../../../corpus/tunes/azmon.yaml");
const ARR: &str = include_str!("../../../corpus/arrangements/azmon/azmon-satb.yaml");

/// Discover LilyPond or skip the test with a named reason.
macro_rules! lilypond_or_skip {
    () => {
        match Lilypond::discover() {
            Ok(ly) => ly,
            Err(e) => {
                eprintln!("SKIP (lilypond unavailable): {e}");
                return;
            }
        }
    };
}

#[test]
fn renders_a_nonempty_pdf() {
    // NOTE: uncached LilyPond PDF bytes are *not* reproducible — cairo embeds a
    // random PDF `/ID` (SOURCE_DATE_EPOCH fixes only the timestamp). Byte
    // stability is provided by the cache, proved in `second_render_is_a_cache_hit`;
    // the underlying determinism is EPIC-05's LilySource, tested there.
    let ly = lilypond_or_skip!();
    let src = Fixture::amazing_grace_source(false);
    let out = Fixture::scratch("pdf");
    let req = RenderRequest {
        formats: Formats::PDF,
        out_dir: out.clone(),
        basename: "amazing-grace".into(),
        cache: None,
        resolution_dpi: None,
    };

    let rendered = ly.render(&src, &req).expect("render pdf");
    assert_eq!(rendered.artifacts.len(), 1);
    let pdf = &rendered.artifacts[0];
    assert_eq!(pdf.format, hymn_render::Format::Pdf);
    assert!(pdf.path.exists());
    assert!(
        std::fs::metadata(&pdf.path).unwrap().len() > 0,
        "pdf non-empty"
    );
    assert_eq!(pdf.hash.len(), 16, "hash is a 16-hex FNV digest");

    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn midi_variant_yields_a_midi_artifact() {
    let ly = lilypond_or_skip!();
    let src = Fixture::amazing_grace_source(true);
    let out = Fixture::scratch("midi");
    let req = RenderRequest {
        formats: Formats::PDF | Formats::MIDI,
        out_dir: out.clone(),
        basename: "amazing-grace".into(),
        cache: None,
        resolution_dpi: None,
    };
    let rendered = ly.render(&src, &req).expect("render pdf+midi");
    assert!(
        rendered
            .artifacts
            .iter()
            .any(|a| a.format == hymn_render::Format::Midi),
        "expected a .midi artifact, got {:?}",
        rendered.artifacts
    );
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_piece_of_two_pages_gives_two_svg_and_two_png_files() {
    let ly = lilypond_or_skip!();
    let src = LilySource::from_raw("\\version \"2.24.0\"\n{ c'1 \\pageBreak c'1 }\n");
    let out = Fixture::scratch("two-pages");
    let req = RenderRequest {
        formats: Formats::SVG | Formats::PNG,
        out_dir: out.clone(),
        basename: "two".into(),
        cache: None,
        resolution_dpi: None,
    };
    let rendered = ly.render(&src, &req).expect("render two pages");
    let names: Vec<_> = rendered
        .artifacts
        .iter()
        .map(|a| a.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["two-1.svg", "two-2.svg", "two-1.png", "two-2.png"]);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn second_render_is_a_cache_hit() {
    let ly = lilypond_or_skip!();
    let src = Fixture::amazing_grace_source(false);
    let out = Fixture::scratch("cache-out");
    let cache = Fixture::scratch("cache-store");
    let req = RenderRequest {
        formats: Formats::PDF,
        out_dir: out.clone(),
        basename: "amazing-grace".into(),
        cache: Some(cache.clone()),
        resolution_dpi: None,
    };
    let first = ly.render(&src, &req).expect("first render");
    assert!(!first.from_cache, "first render populates the cache");
    let second = ly.render(&src, &req).expect("second render");
    assert!(second.from_cache, "second render is served from cache");
    assert_eq!(first.artifacts[0].hash, second.artifacts[0].hash);
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn broken_source_yields_located_diagnostics() {
    let ly = lilypond_or_skip!();
    // A deliberately broken document: an undefined command on line 2.
    let src = LilySource::from_raw("\\version \"2.24.0\"\n\\thisIsNotACommand\n");
    let out = Fixture::scratch("broken");
    let req = RenderRequest {
        formats: Formats::PDF,
        out_dir: out.clone(),
        basename: "broken".into(),
        cache: None,
        resolution_dpi: None,
    };
    match ly.render(&src, &req) {
        Err(RenderError::Compile {
            diagnostics,
            raw_stderr,
        }) => {
            assert!(!raw_stderr.is_empty(), "raw stderr preserved");
            assert!(
                diagnostics.iter().any(|d| d.severity == Severity::Error),
                "expected an error diagnostic, got {diagnostics:?}\nstderr:\n{raw_stderr}"
            );
        }
        other => panic!("expected a Compile error, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&out);
}

/// Shared setup for these integration tests.
struct Fixture;

impl Fixture {
    fn amazing_grace_source(midi: bool) -> LilySource {
        let text = hymn_kernel::codec::Yaml::text_from_str(TEXT).unwrap();
        let tune = hymn_kernel::codec::Yaml::tune_from_str(TUNE).unwrap();
        let arr = hymn_kernel::codec::Yaml::arrangement_from_str(ARR).unwrap();
        let hymn = Hymn::pair(
            HymnId::new("amazing-grace-azmon").unwrap(),
            text,
            tune,
            arr,
            PairingPolicy::Strict,
        )
        .unwrap();
        Lily::engrave(
            &hymn,
            &EngraveOptions {
                midi,
                ..Default::default()
            },
        )
        .unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hymn-render-it-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }
}
