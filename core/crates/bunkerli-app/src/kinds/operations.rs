//! The operations, ported from `store/ops/kinds.dart`: the same kinds, JSON, priorities and steps.

use std::collections::{BTreeMap, BTreeSet};

use bunkerli_core::tree::node::normalize_name;
use bunkerli_store::ops::{NewOperation, Priority};
use bunkerli_store::{Error, Result};
use serde_json::{Value, json};

use super::specs::*;
use super::steps::Step;

fn random_id() -> String {
    bunkerli_core::vault::random_id()
}

fn operation(kind: &str, spec: Value, steps: Vec<Value>) -> NewOperation {
    let mut spec = spec;
    if let Value::Object(map) = &mut spec {
        let mut with_type = serde_json::Map::new();
        with_type.insert("type".into(), json!(kind));
        with_type.extend(std::mem::take(map));
        *map = with_type;
    }
    NewOperation {
        kind: kind.into(),
        spec,
        user_level: true,
        priority: Priority::UserAction,
        open_for_children: false,
        vars: Default::default(),
        steps,
    }
}

/// An operation of steps put together by the caller (`GenericOperation`): a delete or a move
/// across folders with index edits, one commit.
pub fn generic(kind: &str, steps: Vec<Step>) -> NewOperation {
    let steps: Vec<Value> = steps.iter().map(|s| s.to_json(None)).collect();
    let spec = json!({
        "type": "generic", "kind": kind, "user_level": true, "priority": "userAction", "open": false, "vars": {}, "steps": steps,
    });
    NewOperation {
        kind: kind.into(),
        spec,
        user_level: true,
        priority: Priority::UserAction,
        open_for_children: false,
        vars: Default::default(),
        steps,
    }
}

/// A user's upload of files and folders, one version: takes `add_file` and `create_folder`
/// children until closed. It sends their blobs as they are made.
pub fn upload_batch(batch_id: &str, owner: Option<&str>) -> NewOperation {
    let mut spec = json!({"batch_id": batch_id});
    if let Some(owner) = owner {
        spec["owner"] = json!(owner);
    }
    let mut op = operation("upload_batch", spec, vec![Step::UploadBlobs {}.to_json(None), Step::Push {}.to_json(None)]);
    op.priority = Priority::Upload;
    op.open_for_children = true;
    op
}

/// Files that land together or not at all (a photo's original, live clip, thumbnail and record),
/// added to an `upload_batch`. Ids are filled in here, as Dart's `prepared` does.
pub fn add_file(files: Vec<UploadFile>, thumbnail: Option<ThumbSpec>, records: Option<RecordEdits>, copies: Vec<CopySpec>) -> Result<NewOperation> {
    let files: Vec<UploadFile> = files.into_iter().map(|mut f| {
        f.item_id.get_or_insert_with(random_id);
        f
    }).collect();
    let thumbnail = thumbnail.map(|mut t| {
        t.item_id.get_or_insert_with(random_id);
        t
    });
    let copies: Vec<CopySpec> = copies.into_iter().map(|mut c| {
        c.item_id.get_or_insert_with(random_id);
        c
    }).collect();
    let steps = add_file_steps(&files, thumbnail.as_ref(), records.as_ref(), &copies)?;
    let spec = json!({
        "files": files,
        "thumbnail": thumbnail,
        "records": records,
        "copies": copies,
    });
    let mut op = operation("add_file", spec, steps);
    op.priority = Priority::Upload;
    Ok(op)
}

pub fn create_folder(folders: Vec<FolderSpec>) -> NewOperation {
    let folders: Vec<FolderSpec> = folders.into_iter().map(|f| if f.item_id.is_empty() { FolderSpec { path: f.path, item_id: random_id() } } else { f }).collect();
    let steps = vec![Step::CreateFolder { folders: folders.clone(), contents: vec![] }.to_json(None), Step::Push {}.to_json(None)];
    operation("create_folder", json!({"folders": folders}), steps)
}

pub fn delete(paths: Vec<Vec<String>>) -> NewOperation {
    operation("delete", json!({"paths": paths}), vec![Step::Remove { paths: paths.clone() }.to_json(None), Step::Push {}.to_json(None)])
}

pub fn move_items(moves: Vec<MoveSpec>) -> NewOperation {
    operation("move_items", json!({"moves": moves}), vec![Step::Move { moves: moves.clone() }.to_json(None), Step::Push {}.to_json(None)])
}

/// The source paths of `move_items` operations not yet carried out on the local head. Work that
/// picks what to move by reading the head leaves these out, or it queues them a second time and
/// the second move fails once the first has run.
pub fn queued_move_sources(store: &bunkerli_store::Store) -> bunkerli_store::Result<std::collections::HashSet<Vec<String>>> {
    let specs: Vec<String> = store.read(|db| {
        let mut stmt = db.prepare("SELECT spec FROM operations WHERE kind = 'move_items' AND state = 'open'")?;
        Ok(stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?)
    })?;
    let mut sources = std::collections::HashSet::new();
    for spec in specs {
        let spec: Value = serde_json::from_str(&spec)?;
        for m in spec["moves"].as_array().into_iter().flatten() {
            if let Ok(source) = serde_json::from_value::<Vec<String>>(m["source"].clone()) {
                sources.insert(source);
            }
        }
    }
    Ok(sources)
}

pub fn rename(parent: Vec<String>, renames: Vec<RenameSpec>) -> NewOperation {
    let moves: Vec<MoveSpec> = renames
        .iter()
        .map(|r| {
            let mut source = parent.clone();
            source.push(r.from.clone());
            MoveSpec { source, destination: parent.clone(), name: r.to.clone() }
        })
        .collect();
    operation("rename", json!({"parent": parent, "renames": renames}), vec![Step::Move { moves }.to_json(None), Step::Push {}.to_json(None)])
}

pub fn restore(entries: Vec<RestoreSpec>) -> NewOperation {
    operation("restore", json!({"entries": entries}), vec![Step::Restore { entries: entries.clone() }.to_json(None), Step::Push {}.to_json(None)])
}

/// A file's unresolved versions settled (features.md "Conflicting edits of one file").
pub fn resolve_conflict(path: Vec<String>, keep: Option<String>, expected: Value) -> NewOperation {
    let step = Step::ResolveConflict { path: path.clone(), keep: keep.clone(), expected };
    operation("resolve_conflict", json!({"path": path, "keep": keep}), vec![step.to_json(None), Step::Push {}.to_json(None)])
}

/// Lost & found items deleted for good, as one operation (one deletion on the server).
pub fn purge(items: Vec<Value>) -> NewOperation {
    operation("purge", json!({"count": items.len()}), vec![Step::Purge { items }.to_json(None)])
}

/// An edit of photo-index records (flags, fields, creates, deletes), in one operation.
pub fn edit_records(index_path: Vec<String>, ops: Vec<Value>) -> NewOperation {
    operation(
        "edit_records",
        json!({"index_path": index_path, "ops": ops}),
        vec![
            Step::EditRecords { index_path: index_path.clone(), ops: ops.clone(), ordered: true, follow: None }.to_json(None),
            Step::Push {}.to_json(None),
        ],
    )
}

/// The most index edits one operation carries; `VaultUploads.editIndex` splits longer lists.
pub const INDEX_OPS_PER_OPERATION: usize = 2000;

/// The steps of an operation that adds `files`, the first one's `thumb`nail and the `records` for
/// them. All the files and their record land together or not at all: they are one operation.
pub fn add_file_steps(files: &[UploadFile], thumb: Option<&ThumbSpec>, records: Option<&RecordEdits>, copies: &[CopySpec]) -> Result<Vec<Value>> {
    let mut steps: Vec<Value> = Vec::new();
    let mut add = |step: Step, deps: &[usize]| -> usize {
        let mut d: Vec<i64> = deps.iter().map(|d| *d as i64).collect::<BTreeSet<_>>().into_iter().collect();
        d.sort();
        steps.push(step.to_json(Some(&d)));
        steps.len() - 1
    };
    let path_key = |path: &[String]| -> String { serde_json::to_string(&path.iter().map(|p| normalize_name(p).into_owned()).collect::<Vec<_>>()).unwrap() };

    let mut stages = Vec::new();
    let mut creates = Vec::new();
    let mut encrypted = Vec::new();
    let mut substitutions: BTreeMap<String, usize> = BTreeMap::new();
    for (i, file) in files.iter().enumerate() {
        stages.push(add(Step::StageFile { source: Some(file.source.clone()), source_var: None, out_var: staged_var(i), consume: file.consume_source }, &[]));
        creates.push(add(
            Step::CreateEntry { path: file.path(), size: file.size, modified: file.modified, created: file.created, item_id: file.item_id.clone().unwrap_or_default() },
            &[],
        ));
    }
    let placed: Vec<(&CopySpec, usize)> = copies
        .iter()
        .filter_map(|c| files.iter().position(|f| f.path().join("/") == c.from.join("/")).map(|i| (c, i)))
        .collect();
    let mut copy_creates = Vec::new();
    for (copy, i) in &placed {
        let file = &files[*i];
        copy_creates.push(add(
            Step::CreateEntry { path: copy.path.clone(), size: file.size, modified: file.modified, created: file.created, item_id: copy.item_id.clone().unwrap_or_default() },
            &[],
        ));
    }
    let thumb_index = files.len();
    let (mut thumb_create, mut thumb_made, mut thumb_stage) = (None, None, None);
    if let Some(thumb) = thumb {
        if files.is_empty() {
            return Err(Error::Format("a thumbnail needs a source file".into()));
        }
        thumb_create = Some(add(Step::CreateEntry { path: thumb.path(), size: 0, modified: None, created: None, item_id: thumb.item_id.clone().unwrap_or_default() }, &[]));
        thumb_made = Some(add(Step::MakeThumbnail { staged_var: staged_var(0), kind: thumb.kind.clone() }, &[stages[0]]));
        thumb_stage = Some(add(
            Step::If {
                variable: "thumb".into(),
                then: Box::new(Step::StageFile { source: None, source_var: Some("thumb".into()), out_var: staged_var(thumb_index), consume: true }),
                negate: false,
            },
            &[thumb_made.unwrap()],
        ));
    }
    for (i, file) in files.iter().enumerate() {
        let mut deps = vec![stages[i]];
        if i == 0 {
            deps.extend(thumb_made);
        }
        encrypted.push(add(Step::Encrypt { staged_var: staged_var(i), hash_var: hash_var(i), size_var: size_var(i), keep_staged: file.seed_preview }, &deps));
    }
    let mut thumb_encrypted = None;
    if let Some(thumb) = thumb {
        thumb_encrypted = Some(add(
            Step::If {
                variable: "thumb".into(),
                then: Box::new(Step::Encrypt { staged_var: staged_var(thumb_index), hash_var: hash_var(thumb_index), size_var: size_var(thumb_index), keep_staged: thumb.seed_preview }),
                negate: false,
            },
            &[thumb_stage.unwrap()],
        ));
    }
    for (i, file) in files.iter().enumerate() {
        let mut entries = vec![EntrySpec {
            path: file.path(),
            hash_var: hash_var(i),
            size_var: size_var(i),
            modified: file.modified,
            created: file.created,
            item_id: file.item_id.clone().unwrap_or_default(),
            optional: false,
        }];
        for (copy, source) in &placed {
            if *source == i {
                entries.push(EntrySpec {
                    path: copy.path.clone(),
                    hash_var: hash_var(i),
                    size_var: size_var(i),
                    modified: file.modified,
                    created: file.created,
                    item_id: copy.item_id.clone().unwrap_or_default(),
                    optional: false,
                });
            }
        }
        let mut deps = vec![encrypted[i], creates[i]];
        for (c, (_, source)) in placed.iter().enumerate() {
            if *source == i {
                deps.push(copy_creates[c]);
            }
        }
        let idx = add(Step::SetEntries { entries: entries.clone() }, &deps);
        for e in &entries {
            substitutions.insert(path_key(&e.path), idx);
        }
    }
    if let Some(thumb) = thumb {
        let idx = add(
            Step::SetEntries {
                entries: vec![EntrySpec {
                    path: thumb.path(),
                    hash_var: hash_var(thumb_index),
                    size_var: size_var(thumb_index),
                    modified: None,
                    created: None,
                    item_id: thumb.item_id.clone().unwrap_or_default(),
                    optional: true,
                }],
            },
            &[thumb_encrypted.unwrap(), thumb_create.unwrap()],
        );
        substitutions.insert(path_key(&thumb.path()), idx);
    }
    if let Some(records) = records {
        let mut dependencies: BTreeSet<usize> = creates.iter().chain(copy_creates.iter()).copied().collect();
        dependencies.extend(thumb_create);
        let mut has_references = false;
        fn walk(value: &Value, subs: &BTreeMap<String, usize>, deps: &mut BTreeSet<usize>, has: &mut bool, key: &dyn Fn(&[String]) -> String) {
            match value {
                Value::Object(map) => {
                    if let Some(Value::Array(path)) = map.get("path") {
                        let path: Vec<String> = path.iter().filter_map(|p| p.as_str().map(String::from)).collect();
                        if let Some(dep) = subs.get(&key(&path)) {
                            *has = true;
                            deps.insert(*dep);
                        }
                    }
                    for child in map.values() {
                        walk(child, subs, deps, has, key);
                    }
                }
                Value::Array(items) => items.iter().for_each(|c| walk(c, subs, deps, has, key)),
                _ => {}
            }
        }
        walk(&Value::Array(records.ops.clone()), &substitutions, &mut dependencies, &mut has_references, &path_key);
        if let Some(thumb) = thumb {
            dependencies.insert(substitutions[&path_key(&thumb.path())]);
        }
        if !has_references {
            dependencies.extend(substitutions.values());
        }
        let follow = files.first().and_then(|f| f.item_id.clone().map(|item| Follow { item, path: f.path() }));
        let deps: Vec<usize> = dependencies.into_iter().collect();
        add(
            Step::If {
                variable: "orphaned".into(),
                then: Box::new(Step::EditRecords { index_path: records.index_path.clone(), ops: records.ops.clone(), ordered: false, follow }),
                negate: true,
            },
            &deps,
        );
    }
    for (i, file) in files.iter().enumerate() {
        if file.seed_preview {
            add(Step::SeedPreview { hash_var: hash_var(i), name: file.name.clone(), staged_var: staged_var(i) }, &[encrypted[i]]);
        }
    }
    if let Some(thumb) = thumb {
        if thumb.seed_preview {
            add(
                Step::If {
                    variable: hash_var(thumb_index),
                    then: Box::new(Step::SeedPreview { hash_var: hash_var(thumb_index), name: thumb.name.clone(), staged_var: staged_var(thumb_index) }),
                    negate: false,
                },
                &[thumb_encrypted.unwrap()],
            );
        }
    }
    Ok(steps)
}
