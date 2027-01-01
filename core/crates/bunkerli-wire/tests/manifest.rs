//! `core/wire-manifest.md` is the reviewed list of what a Bunkerli server is sent: every `Wire`
//! endpoint with each field's class, and every `#[exempt]` with its reason. This test fails when
//! the code and the file differ; `UPDATE_WIRE_MANIFEST=1 cargo test -p bunkerli-wire --test manifest`
//! writes the file again, so the change is part of the diff a reviewer reads.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use quote::ToTokens;
use syn::{Attribute, Item, LitStr};

struct Endpoint {
    file: String,
    name: String,
    method: String,
    route: String,
    fields: Vec<(String, String, String, String)>,
}

struct Exemption {
    file: String,
    item: String,
    reason: String,
}

fn core_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_dir() {
            if name != "target" && name != "tests" && name != "benches" && name != "examples" {
                rust_files(&path, out);
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

fn derives_wire(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("derive") && a.to_token_stream().to_string().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "Wire"))
}

fn exempt_reason(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find(|a| a.path().segments.last().is_some_and(|s| s.ident == "exempt")).map(|a| a.parse_args::<LitStr>().unwrap().value())
}

fn wire_args(attrs: &[Attribute]) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for attr in attrs.iter().filter(|a| a.path().is_ident("wire")) {
        attr.parse_nested_meta(|meta| {
            let key = meta.path.get_ident().unwrap().to_string();
            let value = if meta.input.peek(syn::Token![=]) { Some(meta.value()?.parse::<LitStr>()?.value()) } else { None };
            out.push((key, value));
            Ok(())
        })
        .unwrap();
    }
    out
}

fn item_name(item: &Item) -> String {
    match item {
        Item::Fn(f) => format!("fn {}", f.sig.ident),
        Item::Impl(i) => format!("impl {}", i.self_ty.to_token_stream().to_string().replace(' ', "")),
        Item::Mod(m) => format!("mod {}", m.ident),
        other => other.to_token_stream().to_string().chars().take(40).collect(),
    }
}

fn visit(items: &[Item], file: &str, endpoints: &mut Vec<Endpoint>, exemptions: &mut Vec<Exemption>, raw_allows: &mut Vec<String>) {
    for item in items {
        let attrs: &[Attribute] = match item {
            Item::Fn(f) => &f.attrs,
            Item::Impl(i) => &i.attrs,
            Item::Mod(m) => &m.attrs,
            Item::Struct(s) => &s.attrs,
            _ => &[],
        };
        if let Some(reason) = exempt_reason(attrs) {
            exemptions.push(Exemption { file: file.into(), item: item_name(item), reason });
        }
        if !file.starts_with("crates/bunkerli-wire") && item.to_token_stream().to_string().contains("disallowed_methods") {
            raw_allows.push(format!("{file}: {}", item_name(item)));
        }
        match item {
            Item::Struct(s) if derives_wire(&s.attrs) => {
                let top = wire_args(&s.attrs);
                let get = |k: &str| top.iter().find(|(key, _)| key == k).and_then(|(_, v)| v.clone()).unwrap_or_default();
                let route = get("route");
                let encoded = !get("encode").is_empty();
                let fields = s
                    .fields
                    .iter()
                    .map(|f| {
                        let ident = f.ident.as_ref().unwrap().to_string();
                        let args = wire_args(&f.attrs);
                        let class = args.iter().map(|(k, _)| k.as_str()).find(|k| ["ciphertext", "hash", "credential", "protocol", "plaintext"].contains(k)).unwrap_or("?").to_string();
                        let arg = |k: &str| args.iter().find(|(key, _)| key == k);
                        let name = arg("rename").and_then(|(_, v)| v.clone()).unwrap_or_else(|| ident.clone());
                        let place = if route.contains(&format!("{{{ident}}}")) {
                            "path".to_string()
                        } else if arg("query").is_some() {
                            "query".into()
                        } else if let Some((_, Some(h))) = arg("header") {
                            return (h.clone(), class, "header".into(), arg("reason").and_then(|(_, v)| v.clone()).unwrap_or_default());
                        } else if arg("body").is_some() || encoded {
                            "body".into()
                        } else {
                            "json".into()
                        };
                        (name, class, place, arg("reason").and_then(|(_, v)| v.clone()).unwrap_or_default())
                    })
                    .collect();
                endpoints.push(Endpoint { file: file.into(), name: s.ident.to_string(), method: get("method"), route, fields });
            }
            Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    visit(inner, file, endpoints, exemptions, raw_allows);
                }
            }
            Item::Impl(i) => {
                for it in &i.items {
                    if let syn::ImplItem::Fn(f) = it {
                        if let Some(reason) = exempt_reason(&f.attrs) {
                            exemptions.push(Exemption { file: file.into(), item: format!("{}::{}", item_name(item), f.sig.ident), reason });
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn render() -> (String, Vec<String>) {
    let core = core_dir();
    let mut files = Vec::new();
    rust_files(&core.join("crates"), &mut files);
    let mut endpoints = Vec::new();
    let mut exemptions = Vec::new();
    let mut raw_allows = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let rel = path.strip_prefix(&core).unwrap().to_string_lossy().into_owned();
        let Ok(file) = syn::parse_file(&text) else { panic!("{rel} does not parse") };
        visit(&file.items, &rel, &mut endpoints, &mut exemptions, &mut raw_allows);
    }
    let mut out = String::new();
    out.push_str("# What a Bunkerli server is sent\n\n");
    out.push_str("Generated by `cargo test -p bunkerli-wire --test manifest` (`UPDATE_WIRE_MANIFEST=1` to rewrite). Do not edit by hand: change the `#[wire(...)]` annotations, regenerate, and review the diff. Classes are defined in `crates/bunkerli-wire/src/lib.rs`.\n\n");
    let plaintext: Vec<String> = endpoints
        .iter()
        .flat_map(|e| e.fields.iter().filter(|f| f.1 == "plaintext").map(move |f| format!("- `{} {}` {} ({}): {}", e.method, e.route, f.0, f.2, f.3)))
        .collect();
    let _ = writeln!(out, "## Plaintext the server can read ({})\n", plaintext.len());
    for line in &plaintext {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out, "\nEvery request also carries the session token as `authorization: Bearer` (credential) once signed in.\n");
    let _ = writeln!(out, "## Endpoints ({})\n", endpoints.len());
    for e in &endpoints {
        let _ = writeln!(out, "### `{} {}`\n\n`{}` in `{}`\n", e.method, e.route, e.name, e.file);
        if e.fields.is_empty() {
            out.push_str("Sends nothing.\n\n");
            continue;
        }
        out.push_str("| field | class | in | reason |\n|---|---|---|---|\n");
        for (name, class, place, reason) in &e.fields {
            let _ = writeln!(out, "| `{name}` | {class} | {place} | {reason} |");
        }
        out.push('\n');
    }
    let _ = writeln!(out, "## Exemptions ({})\n", exemptions.len());
    out.push_str("Code allowed to build HTTP requests without a `Wire` value.\n\n| where | item | reason |\n|---|---|---|\n");
    for x in &exemptions {
        let _ = writeln!(out, "| `{}` | `{}` | {} |", x.file, x.item, x.reason);
    }
    (out, raw_allows)
}

#[test]
fn manifest_is_current() {
    let (text, raw_allows) = render();
    assert!(
        raw_allows.is_empty(),
        "allow(clippy::disallowed_methods) outside bunkerli-wire; use #[bunkerli_wire::exempt(\"why\")] so it is listed:\n{}",
        raw_allows.join("\n")
    );
    let path = core_dir().join("wire-manifest.md");
    if std::env::var_os("UPDATE_WIRE_MANIFEST").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        current == text,
        "core/wire-manifest.md is out of date with the #[wire] annotations and #[exempt]s.\nRun `UPDATE_WIRE_MANIFEST=1 cargo test -p bunkerli-wire --test manifest` and review the diff."
    );
}
