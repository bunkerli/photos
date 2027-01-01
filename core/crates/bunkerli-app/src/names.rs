//! Names of files and folders (`utils/names.dart`).

use std::collections::BTreeSet;

use bunkerli_core::tree::node::normalize_name;

/// `name`, or "name (2)", "name (3)", ... if it is taken: "photo (2).jpg". Folders pass `is_dir`
/// so a dot in their name isn't mistaken for an extension. `name` is normalized first and `taken`
/// must hold stored names.
pub fn unique_name(name: &str, taken: &BTreeSet<String>, is_dir: bool) -> String {
    let name = normalize_name(name).into_owned();
    if !taken.contains(&name) {
        return name;
    }
    let (mut stem, mut extension) = (name.clone(), String::new());
    if let Some(dot) = name.rfind('.') {
        if !is_dir && dot > 0 && dot < name.len() - 1 {
            stem = name[..dot].to_string();
            extension = name[dot..].to_string();
        }
    }
    let mut n = 2;
    loop {
        let candidate = format!("{stem} ({n}){extension}");
        if !taken.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}
