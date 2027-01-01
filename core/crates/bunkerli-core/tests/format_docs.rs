//! docs/formats.md is made from `bunkerli_core::schema`: this test fails when the page is out of date
//! (`scripts/generate-format-docs.sh` writes it) or when a field constant has no description.

use std::path::PathBuf;

use bunkerli_core::schema::{FORMATS, Numbering, markdown};

fn page() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs/formats.md")
}

#[test]
fn the_page_is_current() {
    let made = markdown();
    if std::env::var_os("UPDATE_FORMAT_DOCS").is_some() {
        std::fs::write(page(), &made).unwrap();
        return;
    }
    let current = std::fs::read_to_string(page()).unwrap_or_default();
    assert!(current == made, "docs/formats.md is out of date: run scripts/generate-format-docs.sh");
}

/// The `pub const NAME: u64 = <number>;` lines of `pub mod <module> {` in `source`.
fn constants(source: &str, module: &str) -> Vec<(String, u64)> {
    let start = source.find(&format!("pub mod {module} {{")).unwrap_or_else(|| panic!("no module {module}"));
    let body = &source[start..];
    let body = &body[..body.find("\n}").unwrap()];
    body.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("pub const ")?;
            let (name, value) = rest.split_once(": u64 = ")?;
            Some((name.to_string(), value.trim_end_matches(';').parse().ok()?))
        })
        .collect()
}

fn described(titles: &[&str]) -> Vec<u64> {
    FORMATS.iter().filter(|f| titles.contains(&f.title)).flat_map(|f| f.fields.iter().map(|field| field.number)).collect()
}

#[test]
fn every_field_constant_is_described() {
    let photo_index = include_str!("../src/tree/photo_index.rs");
    let node = include_str!("../src/tree/node.rs");
    let checks = [
        (constants(photo_index, "field"), described(&["Photo record", "Duplicates record", "Search record", "Faces record", "Person record"])),
        (constants(photo_index, "flag"), described(&["Photo flags"])),
        (constants(node, "entry_field"), described(&["Directory entry"])),
        (constants(node, "conflict_field"), described(&["Conflict version"])),
    ];
    for (found, numbers) in checks {
        assert!(!found.is_empty());
        for (name, number) in found {
            assert!(numbers.contains(&number), "{name} ({number}) is not described in bunkerli_core::schema");
        }
    }
}

#[test]
fn every_format_has_fields_with_examples_and_reasons() {
    for format in FORMATS {
        assert!(!format.fields.is_empty(), "{}", format.title);
        let mut numbers: Vec<u64> = format.fields.iter().map(|f| f.number).collect();
        numbers.dedup();
        assert_eq!(numbers.len(), format.fields.len(), "{} numbers a field twice", format.title);
        for field in format.fields {
            assert!(!field.example.is_empty() && !field.why.is_empty() && !field.kind.is_empty(), "{} {}", format.title, field.name);
        }
        if format.numbering == Numbering::Bit {
            assert!(format.fields.iter().all(|f| f.number.is_power_of_two()), "{}", format.title);
        }
    }
}
