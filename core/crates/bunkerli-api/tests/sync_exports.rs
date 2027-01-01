//! Every export of bunkerli-api and bunkerli-keep-api is `async` (its work runs on the core's blocking
//! pool, see `bunkerli_api::blocking`) unless `sync-exports.txt` lists it: the reads a UI makes on its
//! main thread, which must only return what the core has worked out already, and calls that only
//! hand work to the core. A new synchronous export fails here until it is listed on purpose.

use bunkerli_api::Wait;
use std::collections::BTreeSet;
use std::path::Path;

fn exported(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| a.path().segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>() == ["uniffi", "export"])
}

fn sync_exports(dir: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sync_exports(&path, out);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let file = syn::parse_file(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for item in file.items {
            match item {
                syn::Item::Impl(i) if exported(&i.attrs) && i.trait_.is_none() => {
                    let syn::Type::Path(owner) = &*i.self_ty else { continue };
                    let owner = owner.path.segments.last().unwrap().ident.to_string();
                    for f in i.items {
                        if let syn::ImplItem::Fn(f) = f
                            && f.sig.asyncness.is_none()
                        {
                            out.insert(format!("{owner}.{}", f.sig.ident));
                        }
                    }
                }
                syn::Item::Fn(f) if exported(&f.attrs) && f.sig.asyncness.is_none() => {
                    out.insert(format!(".{}", f.sig.ident));
                }
                _ => {}
            }
        }
    }
}

#[test]
fn only_listed_exports_are_synchronous() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut found = BTreeSet::new();
    sync_exports(&crates.join("bunkerli-api/src"), &mut found);
    sync_exports(&crates.join("bunkerli-keep-api/src"), &mut found);
    let listed: BTreeSet<String> = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("sync-exports.txt"))
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect();
    let unlisted: Vec<_> = found.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&found).collect();
    assert!(
        unlisted.is_empty() && stale.is_empty(),
        "synchronous exports not in sync-exports.txt (make them `async` with `blocking`, or list them if they only read what the core has worked out): {unlisted:?}; listed but not synchronous exports: {stale:?}"
    );
}
