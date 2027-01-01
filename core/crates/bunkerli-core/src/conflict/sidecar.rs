//! A photo's XMP sidecar both sides changed, merged property by property (features.md
//! "Conflicting edits of a photo's details"): a property is an element or attribute of an
//! `rdf:Description`, known by its prefixed name and compared as written. A property only one
//! side changed takes that side's; both changed it differently → the sidecar modified later
//! wins, and for the properties a person sets the other is reported so the record can keep it.

use std::collections::{BTreeMap, BTreeSet};

use crate::cbor::Value;
use crate::tree::photo_index::{PhotoRecord, field, flag};
use crate::xml::{Document, Element, Node};
#[cfg(not(target_arch = "wasm32"))]
use crate::{error::Result, roots::placeholder::is_placeholder, tree::node::{EntryKind, TreeEntry}, vault::{Engine, Op}};

/// A property both sides changed: its field number in the record, and the losing value as
/// written (`None`: the losing side had removed it).
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyClash {
    pub field: u64,
    pub lost: Option<String>,
    pub lost_at: u64,
    /// The value the merged sidecar has, as written.
    pub kept: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MergedSidecar {
    pub xml: String,
    pub clashes: Vec<PropertyClash>,
}

fn element_xml(e: &Element) -> String {
    Document { nodes: vec![Node::Element(e.clone())] }.to_xml_string()
}

fn leaf(name: &str, value: &str) -> Element {
    Element { name: name.into(), attrs: Vec::new(), children: vec![Node::Text(value.into())], self_closing: false }
}

fn for_each_description(nodes: &mut [Node], work: &mut impl FnMut(&mut Element)) {
    for n in nodes {
        if let Node::Element(e) = n {
            if e.name == "rdf:Description" {
                work(e);
            }
            for_each_description(&mut e.children, work);
        }
    }
}

/// Every property of every `rdf:Description`, as written: an element as its XML, an attribute
/// as the element it stands for.
fn properties(doc: &Document) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for d in doc.root_elements().into_iter().filter(|e| e.name == "rdf:Description") {
        for (k, v, _) in &d.attrs {
            if !k.starts_with("xmlns") && k != "rdf:about" {
                out.entry(k.clone()).or_insert_with(|| element_xml(&leaf(k, v)));
            }
        }
        for c in &d.children {
            if let Node::Element(e) = c {
                out.entry(e.name.clone()).or_insert_with(|| element_xml(e));
            }
        }
    }
    out
}

/// `doc` with property `name` set to `value` (its XML; none removes it), declaring its prefix
/// from `from` if `doc` lacks it.
fn set_property(doc: &mut Document, name: &str, value: Option<&str>, from: &Document) -> Option<()> {
    for_each_description(&mut doc.nodes, &mut |d| {
        d.attrs.retain(|(k, _, _)| k != name);
        d.children.retain(|c| !matches!(c, Node::Element(e) if e.name == name));
    });
    let Some(value) = value else { return Some(()) };
    let element = match Document::parse(value)?.nodes.into_iter().next()? {
        Node::Element(e) => e,
        _ => return None,
    };
    let prefix = name.split_once(':').map(|(p, _)| format!("xmlns:{p}"));
    let declared = |d: &Document, attr: &str| d.root_elements().into_iter().find_map(|e| e.attrs.iter().find(|(k, _, _)| k == attr).cloned());
    let missing = prefix.as_deref().filter(|p| declared(doc, p).is_none()).and_then(|p| declared(from, p));
    let description = doc.description_mut()?;
    if let Some(ns) = missing {
        description.attrs.push(ns);
    }
    description.self_closing = false;
    description.children.push(Node::Element(element));
    Some(())
}

/// Property `name` of the sidecar `xml`, as written; none if it has none or does not parse.
pub fn property(xml: &str, name: &str) -> Option<String> {
    properties(&Document::parse(xml)?).remove(name)
}

/// The sidecar `xml` with property `name` set to `value` (as written; none removes it).
pub fn with_property(xml: &str, name: &str, value: Option<&str>) -> Option<String> {
    let mut doc = Document::parse(xml)?;
    let from = doc.clone();
    set_property(&mut doc, name, value, &from)?;
    Some(doc.to_xml_string())
}

/// Merges `keep` and `other` since `ancestor` (none: the sidecar is new on both sides). `*_at` is
/// each sidecar's modified time (Unix ms); `keep` decides an equal time. None if any of them does
/// not parse.
pub fn merge_sidecars(ancestor: Option<&str>, keep: &str, keep_at: u64, other: &str, other_at: u64) -> Option<MergedSidecar> {
    let (keep_doc, other_doc) = (Document::parse(keep)?, Document::parse(other)?);
    let a = match ancestor {
        Some(xml) => properties(&Document::parse(xml)?),
        None => BTreeMap::new(),
    };
    let (k, o) = (properties(&keep_doc), properties(&other_doc));
    let keep_wins = keep_at >= other_at;
    let mut merged = keep_doc.clone();
    let mut clashes = Vec::new();
    let names: BTreeSet<&String> = a.keys().chain(k.keys()).chain(o.keys()).collect();
    for name in names {
        let (av, kv, ov) = (a.get(name), k.get(name), o.get(name));
        let chosen = if kv == ov || ov == av {
            kv
        } else if kv == av {
            ov
        } else {
            let (win, lose, lose_at) = if keep_wins { (kv, ov, other_at) } else { (ov, kv, keep_at) };
            if let Some((number, _)) = field::SIDECAR.iter().find(|(_, n)| *n == name.as_str()) {
                clashes.push(PropertyClash { field: *number, lost: lose.cloned(), lost_at: lose_at, kept: win.cloned() });
            }
            win
        };
        if chosen != kv {
            set_property(&mut merged, name, chosen.map(String::as_str), &other_doc)?;
        }
    }
    Some(MergedSidecar { xml: merged.to_xml_string(), clashes })
}

/// The library folder and photo id of a sidecar at `path` (`<library>/.meta/<id>.xmp`).
pub fn sidecar_of(path: &[String]) -> Option<(Vec<String>, String)> {
    let (name, dir) = path.split_last()?;
    let (meta, library) = dir.split_last()?;
    if meta != ".meta" {
        return None;
    }
    Some((library.to_vec(), name.strip_suffix(".xmp")?.to_string()))
}

/// The quarter turns a `bunkerli:Rotation` property as written stands for (none: not rotated).
pub fn quarter_turns(rotation: Option<&str>) -> Option<u64> {
    let Some(xml) = rotation else { return Some(0) };
    let Some(Node::Element(e)) = Document::parse(xml)?.nodes.into_iter().next() else { return None };
    let degrees: i64 = e.text().trim().parse().ok()?;
    Some((degrees.rem_euclid(360) / 90) as u64)
}

/// `record` with the losing values of `clashes` added to its unresolved ones, and turned as the
/// merged sidecar is when the rotation clashed.
pub fn with_clashes(record: &PhotoRecord, clashes: &[PropertyClash]) -> PhotoRecord {
    let mut out = record.clone();
    let mut conflicts = out.conflicts();
    for c in clashes {
        if c.field == field::ROTATION {
            if let Some(turns) = quarter_turns(c.kept.as_deref()) {
                out.set_flags((out.flags() & !flag::ROTATION) | (turns * flag::ROTATE1));
            }
        }
        let value = c.lost.clone().map(Value::Text);
        let slot = conflicts.entry(c.field).or_default();
        if !slot.iter().any(|(v, _)| *v == value) {
            slot.push((value, c.lost_at));
        }
    }
    out.set_conflicts(&conflicts);
    out
}

/// The sidecar `keep` and `other` make together since `ancestor`, its content uploaded, and the
/// clashes for the record; none if it cannot be merged per property (one side still uploading,
/// or not XMP), which leaves the file rule.
#[cfg(not(target_arch = "wasm32"))]
pub fn merge_sidecar_files(engine: &Engine, ancestor: Option<&TreeEntry>, keep: &TreeEntry, other: &TreeEntry) -> Result<Option<(TreeEntry, Vec<PropertyClash>)>> {
    let ancestor = ancestor.filter(|a| a.kind == EntryKind::File);
    let mut hashes = vec![keep.hash.clone(), other.hash.clone()];
    hashes.extend(ancestor.map(|a| a.hash.clone()));
    if hashes.iter().any(|h| is_placeholder(h)) {
        return Ok(None);
    }
    let bytes = engine.read_small_files_bytes(&hashes, &Op::default())?;
    let text = |i: usize| std::str::from_utf8(&bytes[i]).ok();
    let (Some(k), Some(o)) = (text(0), text(1)) else { return Ok(None) };
    let a = if ancestor.is_some() { Some(text(2)).flatten() } else { None };
    if ancestor.is_some() && a.is_none() {
        return Ok(None);
    }
    let Some(merged) = merge_sidecars(a, k, keep.modified.unwrap_or(0), o, other.modified.unwrap_or(0)) else { return Ok(None) };
    let modified = keep.modified.max(other.modified);
    let (hash, size) = if merged.xml == k {
        (keep.hash.clone(), keep.size)
    } else {
        let temp = std::env::temp_dir().join(format!("bunkerli-sidecar-{}.xmp", crate::vault::random_id()));
        std::fs::write(&temp, merged.xml.as_bytes())?;
        let added = engine.batch().upload_file(&temp, &Op::default());
        let _ = std::fs::remove_file(&temp);
        let added = added?;
        (added.hash, Some(added.size))
    };
    Ok(Some((TreeEntry { hash, size, modified, conflicts: Vec::new(), ..keep.clone() }, merged.clashes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xmp(props: &str) -> String {
        format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:bunkerli="https://github.com/bunkerli/photos/ns/1.0/">{props}</rdf:Description></rdf:RDF></x:xmpmeta>"#)
    }

    fn props_of(xml: &str) -> BTreeMap<String, String> {
        properties(&Document::parse(xml).unwrap())
    }

    #[test]
    fn changes_to_different_properties_both_land_without_a_clash() {
        let ancestor = xmp("<xmp:Rating>1</xmp:Rating>");
        let rated = xmp("<xmp:Rating>4</xmp:Rating>");
        let described = xmp(r#"<xmp:Rating>1</xmp:Rating><dc:description><rdf:Alt><rdf:li xml:lang="x-default">Beach</rdf:li></rdf:Alt></dc:description>"#);
        let merged = merge_sidecars(Some(&ancestor), &rated, 10, &described, 20).unwrap();
        assert!(merged.clashes.is_empty());
        let p = props_of(&merged.xml);
        assert_eq!(p["xmp:Rating"], "<xmp:Rating>4</xmp:Rating>");
        assert!(p["dc:description"].contains("Beach"));
    }

    #[test]
    fn the_same_property_changed_on_both_goes_to_the_later_sidecar_and_the_other_is_reported() {
        let ancestor = xmp("<xmp:Rating>1</xmp:Rating>");
        let (early, late) = (xmp("<xmp:Rating>2</xmp:Rating>"), xmp("<xmp:Rating>5</xmp:Rating>"));
        for (k, k_at, o, o_at) in [(&early, 10, &late, 20), (&late, 20, &early, 10)] {
            let merged = merge_sidecars(Some(&ancestor), k, k_at, o, o_at).unwrap();
            assert_eq!(props_of(&merged.xml)["xmp:Rating"], "<xmp:Rating>5</xmp:Rating>");
            assert_eq!(merged.clashes, vec![PropertyClash { field: field::RATING, lost: Some("<xmp:Rating>2</xmp:Rating>".into()), lost_at: 10, kept: Some("<xmp:Rating>5</xmp:Rating>".into()) }]);
        }
    }

    #[test]
    fn a_rotation_clash_turns_the_record_as_the_merged_sidecar() {
        let (ancestor, quarter, half) = (xmp(""), xmp("<bunkerli:Rotation>90</bunkerli:Rotation>"), xmp("<bunkerli:Rotation>180</bunkerli:Rotation>"));
        let merged = merge_sidecars(Some(&ancestor), &quarter, 20, &half, 10).unwrap();
        let mut record = PhotoRecord { key: "k".into(), fields: BTreeMap::new() };
        record.set_flags(1 | flag::ROTATION);
        let record = with_clashes(&record, &merged.clashes);
        assert_eq!(record.flags(), 1 | flag::ROTATE1);
        assert_eq!(record.conflicts()[&field::ROTATION], vec![(Some(Value::Text("<bunkerli:Rotation>180</bunkerli:Rotation>".into())), 10)]);
    }

    #[test]
    fn an_attribute_and_the_same_value_as_an_element_are_one_property_and_a_removal_counts() {
        let ancestor = xmp("").replace(r#"rdf:about="""#, r#"rdf:about="" xmp:Rating="3""#);
        let same = xmp("<xmp:Rating>3</xmp:Rating><bunkerli:Rotation>90</bunkerli:Rotation>");
        let removed = xmp("");
        let merged = merge_sidecars(Some(&ancestor), &same, 5, &removed, 9).unwrap();
        let p = props_of(&merged.xml);
        assert!(!p.contains_key("xmp:Rating"), "only the other side changed the rating: it removed it");
        assert_eq!(p["bunkerli:Rotation"], "<bunkerli:Rotation>90</bunkerli:Rotation>");
        assert!(merge_sidecars(None, "<not xml", 1, &removed, 2).is_none());
    }
}
