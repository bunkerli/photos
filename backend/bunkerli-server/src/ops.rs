//! `bunkerli-server ops <command> <storage-root> ...`: the operator's commands,
//! plus `backfill`, which records loose blobs in each vault's index before the server needs it.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::blobs::BlobStore;
use crate::config::{Config, StorageOptions};
use crate::db::Db;
use crate::sql::args;
use crate::storage::Stores;
use crate::time::Clock;
use crate::usage::Usage;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const USAGE: &str = "Usage:
  bunkerli-server ops integrity-check <storage-root>
  bunkerli-server ops disk-usage <storage-root>
  bunkerli-server ops accounts <storage-root>
  bunkerli-server ops account-id <storage-root> <username-or-id>
  bunkerli-server ops delete-account <storage-root> <account-id>
  bunkerli-server ops set-limits <storage-root> <username-or-id> [--storage-gb N] [--traffic-tb N]
  bunkerli-server ops recount-storage <storage-root> [blob-root] [--only <account-id>]
  bunkerli-server ops backfill <storage-root> [blob-root] [--only <account-id>]

accounts lists every account with its storage and this month's traffic against its limits;
account-id prints an account's id (its vault's id), found by username (any case) or id;
delete-account removes one account row (and its sessions, usage, leases and mirrors); stop the server first;
set-limits changes one account's limits (GB and TB are binary: 1024^3 and 1024^4 bytes);
integrity-check and disk-usage take the blob root and cover blob files and packs;
recount-storage sets stored-bytes counts to what the blobs really take on disk, packed and staged ones included;
backfill records every vault's loose blobs in its index (the server also does this in the background).

With Storage__Database set, accounts and indexes are read from Postgres; <storage-root> is then
only where the blob commands look when no blob root is given.";

pub fn run(args: &[String], config: &Config) -> Result<()> {
    if args.len() < 2 {
        bail!("{USAGE}");
    }
    let root = PathBuf::from(&args[1]);
    let storage = StorageOptions { root: root.clone(), blob_root: root.clone(), pack_size: -1, ..config.storage() };
    let rest = &args[2..];
    match args[0].as_str() {
        "integrity-check" => integrity_check(&root),
        "disk-usage" => disk_usage(&root),
        "accounts" => accounts(&storage),
        "account-id" => account_id(&storage, rest),
        "delete-account" => delete_account(&storage, rest),
        "set-limits" => set_limits(&storage, rest),
        "recount-storage" => recount_storage(&storage, rest),
        "backfill" => backfill(&storage, rest),
        other => bail!("Unknown command: {other}\n{USAGE}"),
    }
}

fn format_bytes(bytes: i64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes.unsigned_abs() as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{}{value:.2} {}", if bytes < 0 { "-" } else { "" }, UNITS[unit])
}

fn open(storage: &StorageOptions) -> Result<(Stores, Usage)> {
    let stores = Stores::open(storage, Clock::default())?;
    let usage = Usage::new(stores.db.clone(), Clock::default());
    Ok((stores, usage))
}

fn find_id(db: &Db, who: &str) -> Result<Option<String>> {
    let who = who.to_string();
    db.read_blocking(|c| c.query_opt("SELECT id FROM users WHERE id = ?1 OR username = ?1", args![&who])?.map(|r| r.get(0)).transpose())
}

fn account_ids(db: &Db, only: Option<&str>) -> Result<Vec<String>> {
    db.read_blocking(|c| {
        c.query("SELECT id FROM users WHERE CAST(?1 AS TEXT) IS NULL OR id = ?1 ORDER BY created_at", args![only])?.iter().map(|r| r.get(0)).collect()
    })
}

fn accounts(storage: &StorageOptions) -> Result<()> {
    let (stores, usage) = open(storage)?;
    let db = &stores.db;
    let rows: Vec<(String, String)> = db.read_blocking(|c| {
        c.query("SELECT id, username FROM users ORDER BY created_at", &[])?.iter().map(|r| Ok((r.get(0)?, r.get(1)?))).collect()
    })?;
    if rows.is_empty() {
        println!("No accounts.");
    }
    for (id, username) in rows {
        let Some(s) = usage.get(&id)? else { continue };
        println!(
            "{id}  {username}\n    storage {} of {}\n    traffic {} of {} (in {}, out {}) since {}",
            format_bytes(s.storage_used),
            format_bytes(s.storage_limit),
            format_bytes(s.traffic_in + s.traffic_out),
            format_bytes(s.traffic_limit),
            format_bytes(s.traffic_in),
            format_bytes(s.traffic_out),
            s.period_start.format("%Y-%m-%d"),
        );
    }
    Ok(())
}

fn account_id(storage: &StorageOptions, args: &[String]) -> Result<()> {
    let [who] = args else { bail!("account-id needs one username or account id.") };
    let (stores, _) = open(storage)?;
    match find_id(&stores.db, who)? {
        Some(id) => {
            println!("{id}");
            Ok(())
        }
        None => bail!("No account '{who}'."),
    }
}

fn delete_account(storage: &StorageOptions, args: &[String]) -> Result<()> {
    let [id] = args else { bail!("delete-account needs one account id.") };
    let (stores, _) = open(storage)?;
    let target = id.clone();
    let deleted = stores.db.write_blocking(move |c| c.execute("DELETE FROM users WHERE id = ?1", args![&target]))?;
    println!("{}", if deleted == 0 { format!("No account '{id}'.") } else { format!("Deleted account {id}.") });
    Ok(())
}

fn set_limits(options: &StorageOptions, args: &[String]) -> Result<()> {
    let Some(who) = args.first() else { bail!("set-limits needs a username or account id.") };
    let (mut storage, mut traffic) = (None, None);
    for pair in args[1..].chunks(2) {
        let [option, amount] = pair else { break };
        let amount: f64 = amount.parse().ok().filter(|a: &f64| *a >= 0.0).ok_or_else(|| anyhow::anyhow!("Not a size: {amount}"))?;
        match option.as_str() {
            "--storage-gb" => storage = Some((amount * GIB) as i64),
            "--traffic-tb" => traffic = Some((amount * GIB * 1024.0) as i64),
            other => bail!("Unknown option: {other}"),
        }
    }
    if storage.is_none() && traffic.is_none() {
        bail!("Give --storage-gb and/or --traffic-tb.");
    }
    let (stores, usage) = open(options)?;
    let Some(id) = find_id(&stores.db, who)? else { bail!("No account '{who}'.") };
    usage.set_limits(&id, storage, traffic)?;
    println!("Updated {id}.");
    Ok(())
}

fn roots_and_only(root: &Path, args: &[String]) -> (PathBuf, Option<String>) {
    let (mut blob_root, mut only) = (root.to_path_buf(), None);
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--only" && i + 1 < args.len() {
            only = Some(args[i + 1].clone());
            i += 2;
        } else {
            blob_root = PathBuf::from(&args[i]);
            i += 1;
        }
    }
    (blob_root, only)
}

fn blob_store(storage: &StorageOptions, stores: &Stores, blob_root: &Path) -> Arc<BlobStore> {
    let options = StorageOptions { blob_root: blob_root.to_path_buf(), ..storage.clone() };
    BlobStore::new(&options, Clock::default(), stores.pack_indexes.clone())
}

fn files_under(directory: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![directory.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(t) if t.is_dir() => stack.push(entry.path()),
                Ok(t) if t.is_file() => out.push(entry.path()),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

fn is_temp(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(".tmp-"))
}

fn recount_storage(storage: &StorageOptions, args: &[String]) -> Result<()> {
    let (blob_root, only) = roots_and_only(&storage.root, args);
    let (stores, usage) = open(storage)?;
    let store = blob_store(storage, &stores, &blob_root);
    for id in account_ids(&stores.db, only.as_deref())? {
        let mut bytes = store.packed_bytes(&id)?;
        for path in files_under(&blob_root.join(&id).join("blobs")) {
            if !is_temp(&path) {
                bytes += fs::metadata(&path)?.len() as i64;
            }
        }
        usage.set_storage_used(&id, bytes)?;
        println!("{id}: {}", format_bytes(bytes));
    }
    Ok(())
}

fn backfill(storage: &StorageOptions, args: &[String]) -> Result<()> {
    let (blob_root, only) = roots_and_only(&storage.root, args);
    let (stores, _) = open(storage)?;
    let store = blob_store(storage, &stores, &blob_root);
    for id in account_ids(&stores.db, only.as_deref())? {
        println!("{id}: {} loose blob(s) recorded", store.backfill(&id)?);
    }
    Ok(())
}

/// Each vault directory under `root` that has blobs or packs, in name order. Dot-directories never are.
fn vaults(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = fs::read_dir(root)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(crate::formats::is_vault_id)
                && (p.join("blobs").is_dir() || p.join("packs").is_dir())
        })
        .collect();
    out.sort();
    Ok(out)
}

#[derive(Serialize, Deserialize)]
struct GrowthRecord {
    ts: String,
    total_bytes: i64,
    file_count: i64,
}

fn disk_usage(root: &Path) -> Result<()> {
    if !root.is_dir() {
        bail!("No storage directory found at {}", root.display());
    }
    let (mut total, mut count) = (0i64, 0i64);
    for vault in vaults(root)? {
        let (mut bytes, mut files) = (0i64, 0i64);
        for directory in ["blobs", "packs"] {
            for path in files_under(&vault.join(directory)) {
                if !is_temp(&path) {
                    bytes += fs::metadata(&path)?.len() as i64;
                    files += 1;
                }
            }
        }
        println!("  {}: {} across {files} file(s)", vault.file_name().unwrap().to_string_lossy(), format_bytes(bytes));
        total += bytes;
        count += files;
    }
    let now = chrono::Utc::now();
    let record = GrowthRecord { ts: crate::time::format_utc(now), total_bytes: total, file_count: count };
    let ops = root.join(".ops");
    fs::create_dir_all(&ops)?;
    let log = ops.join("growth.log");
    let previous: Option<GrowthRecord> = fs::read_to_string(&log)
        .ok()
        .and_then(|text| text.lines().rev().find(|l| !l.is_empty()).and_then(|l| serde_json::from_str(l).ok()));
    let mut line = serde_json::to_string(&record)?;
    line.push('\n');
    std::io::Write::write_all(&mut fs::OpenOptions::new().create(true).append(true).open(&log)?, line.as_bytes())?;
    println!("Total store size: {} ({total} bytes) across {count} blob(s).", format_bytes(total));
    let Some(previous) = previous else {
        println!("No prior run to compare against — this is the first growth report.");
        return Ok(());
    };
    let Ok(then) = chrono::DateTime::parse_from_rfc3339(&previous.ts) else { return Ok(()) };
    let hours = (now - then.to_utc()).num_milliseconds() as f64 / 3_600_000.0;
    if hours <= 0.0 {
        return Ok(());
    }
    let (bytes_delta, files_delta) = (total - previous.total_bytes, count - previous.file_count);
    println!(
        "Growth since last run ({hours:.2}h ago): {} ({:.0} bytes/hr), {files_delta} blob(s) ({:.1} blobs/hr).",
        format_bytes(bytes_delta),
        bytes_delta as f64 / hours,
        files_delta as f64 / hours
    );
    Ok(())
}

fn hash_file(path: &Path) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    let mut file = fs::File::open(path)?;
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn integrity_check(root: &Path) -> Result<()> {
    if !root.is_dir() {
        bail!("No storage directory found at {}", root.display());
    }
    let mut checked = 0usize;
    let mut problems = Vec::new();
    for vault in vaults(root)? {
        for path in files_under(&vault.join("packs")) {
            if is_temp(&path) {
                continue;
            }
            let bytes = fs::read(&path)?;
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let actual = blake3::hash(&bytes).to_hex().to_string();
            if actual != name {
                problems.push(format!("{}: pack is named {name}, its bytes hash to {actual}", path.display()));
            }
            let Some(records) = crate::pack::scan(&bytes) else {
                problems.push(format!("{}: not a well-formed pack", path.display()));
                continue;
            };
            for record in &records {
                let at = record.offset as usize;
                let hash = blake3::hash(&bytes[at..at + record.length as usize]);
                if hash.as_bytes() != &record.hash {
                    problems.push(format!(
                        "{}: record at {} names {}, its bytes hash to {}",
                        path.display(),
                        record.offset,
                        hex::encode(record.hash),
                        hash.to_hex()
                    ));
                }
            }
            checked += records.len();
        }
    }
    for vault in vaults(root)? {
        for path in files_under(&vault.join("blobs")) {
            if is_temp(&path) {
                continue;
            }
            checked += 1;
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let actual = hash_file(&path)?;
            let expected = crate::formats::is_hash(&name).then(|| vault.join("blobs").join(&name[..2]).join(&name[2..4]).join(&name));
            if actual != name || expected.as_deref() != Some(path.as_path()) {
                problems.push(format!("{}: filename claims {name}, content hashes to {actual}", path.display()));
            }
        }
    }
    println!("Checked {checked} blob(s).");
    if problems.is_empty() {
        println!("No integrity violations found.");
        return Ok(());
    }
    for problem in &problems {
        eprintln!("  {problem}");
    }
    bail!("{} integrity violation(s)", problems.len())
}
