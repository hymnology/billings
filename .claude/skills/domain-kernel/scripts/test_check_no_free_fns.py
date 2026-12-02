#!/usr/bin/env python3
"""Tests for check_no_free_fns.py. Run: python3 -m unittest <this file>."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from check_no_free_fns import scan_source  # noqa: E402


def names(src: str, path: str = "src/lib.rs") -> list[tuple[str, bool]]:
    """(name, in_test) for each finding."""
    return [(f.name, f.in_test) for f in scan_source(src, Path(path))]


class ScanSource(unittest.TestCase):
    def test_flags_module_level_fns_of_any_visibility(self):
        src = "pub fn a() {}\nfn b() {}\npub(crate) fn c() -> u8 { 1 }\n"
        self.assertEqual(names(src), [("a", False), ("b", False), ("c", False)])

    def test_reports_line_numbers(self):
        src = "\n\npub fn a() {}\n"
        self.assertEqual([f.line for f in scan_source(src, Path("src/lib.rs"))], [3])

    def test_ignores_fns_in_impl_and_trait_blocks(self):
        src = (
            "struct S;\n"
            "impl S { pub fn a() {} fn b(&self) {} }\n"
            "impl<T: Clone> From<T> for S { fn from(_: T) -> S { S } }\n"
            "trait T { fn t(&self); fn d(&self) {} }\n"
        )
        self.assertEqual(names(src), [])

    def test_ignores_fns_nested_inside_fn_bodies(self):
        src = "impl S { fn a() { fn inner() {} inner() } }\n"
        self.assertEqual(names(src), [])

    def test_flags_fns_in_nested_non_test_modules(self):
        src = "mod inner { pub fn a() {} }\n"
        self.assertEqual(names(src), [("a", False)])

    def test_test_module_helpers_are_flagged_as_test(self):
        src = (
            "#[cfg(test)]\nmod tests {\n"
            "    use super::*;\n"
            "    #[test]\n    fn it_works() {}\n"
            "    fn helper() -> u8 { 1 }\n"
            "}\n"
        )
        self.assertEqual(names(src), [("helper", True)])

    def test_test_attribute_fns_are_exempt(self):
        src = "#[test]\nfn top_level_test() {}\n#[tokio::test]\nasync fn t2() {}\n"
        self.assertEqual(names(src), [])

    def test_files_under_tests_dir_count_as_test_code(self):
        src = "fn helper() {}\n#[test]\nfn t() {}\n"
        self.assertEqual(names(src, "crates/x/tests/it.rs"), [("helper", True)])

    def test_main_is_exempt(self):
        self.assertEqual(names("fn main() {}\n", "src/main.rs"), [])

    def test_serde_with_helper_module_is_exempt(self):
        src = (
            "mod as_str {\n"
            "    pub fn serialize<S>(v: &u8, s: S) {}\n"
            "    pub fn deserialize<'de, D>(d: D) {}\n"
            "}\n"
        )
        self.assertEqual(names(src), [])

    def test_deprecated_wrappers_are_exempt(self):
        src = '#[deprecated(note = "use S::a")]\npub fn a() {}\n'
        self.assertEqual(names(src), [])

    def test_ignores_fn_in_strings_comments_and_fn_pointer_types(self):
        src = (
            '// fn commented() {}\n'
            '/* fn block() { /* nested fn x() */ } */\n'
            'const S: &str = "fn in_string() {}";\n'
            'const R: &str = r#"fn raw() { "#;\n'
            "const P: fn(u8) -> u8 = S::id;\n"
            "const C: char = '{';\n"
            "struct L<'a> { x: &'a str }\n"
        )
        self.assertEqual(names(src), [])

    def test_macro_rules_bodies_are_opaque(self):
        src = "macro_rules! m { ($t:ty) => { impl $t { fn x() {} } fn y() {} }; }\n"
        self.assertEqual(names(src), [])

    def test_impl_blocks_after_braced_generics_or_where_clauses(self):
        src = (
            "impl<T> S<T> where T: Fn() -> u8 { fn a() {} }\n"
            "pub fn after() {}\n"
        )
        self.assertEqual(names(src), [("after", False)])

    def test_const_and_unsafe_and_extern_qualifiers(self):
        src = 'pub const fn a() {}\npub unsafe fn b() {}\npub extern "C" fn c() {}\n'
        self.assertEqual(names(src), [("a", False), ("b", False), ("c", False)])

    def test_cfg_not_test_is_not_test_code(self):
        src = "#[cfg(not(test))]\nmod real {\n    pub fn x() {}\n}\n"
        self.assertEqual(names(src), [("x", False)])

    def test_semicolons_inside_brackets_keep_the_impl_header(self):
        src = (
            "impl Tr for [u8; 4] { fn m() {} }\n"
            "impl<T> S<T> where T: Fn() -> [u8; 2] { fn a() {} }\n"
        )
        self.assertEqual(names(src), [])

    def test_test_attributes_with_arguments_and_test_frameworks_are_exempt(self):
        src = (
            '#[tokio::test(flavor = "multi_thread")]\nasync fn t1() {}\n'
            "#[rstest]\nfn t2() {}\n"
            "#[test_case(1)]\nfn t3(x: u8) {}\n"
        )
        self.assertEqual(names(src), [])

    def test_main_is_only_exempt_in_binary_roots(self):
        self.assertEqual(names("fn main() {}\n", "src/lib.rs"), [("main", False)])
        self.assertEqual(names("fn main() {}\n", "src/bin/tool.rs"), [])
        self.assertEqual(names("fn main() {}\n", "examples/tour.rs"), [])
        self.assertEqual(names("fn main() {}\n", "build.rs"), [])


if __name__ == "__main__":
    unittest.main()
