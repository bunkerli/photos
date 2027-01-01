//! Every record the server keeps, column by column, for docs/server-records.md (features.md
//! "Stored format docs"). The tests fail when a table in `db`, `pg` or `pack_index` or a field of a
//! stored JSON record has no description, and when the page is out of date
//! (`scripts/generate-format-docs.sh` writes it).

pub struct Record {
    pub name: &'static str,
    pub json: bool,
    pub stored: &'static str,
    pub about: &'static str,
    pub fields: &'static [Field],
}

pub struct Field {
    pub name: &'static str,
    pub kind: &'static str,
    pub example: &'static str,
    pub why: &'static str,
}

const fn f(name: &'static str, kind: &'static str, example: &'static str, why: &'static str) -> Field {
    Field { name, kind, example, why }
}

const ACCOUNTS: &str = "`<Root>/.accounts/accounts.db` (SQLite), or Postgres";
const POSTGRES: &str = "Postgres; the files backend keeps the same in files (below)";
const PACKS: &str = "`<Root>/<vault>/packs.db` (SQLite, one per vault)";
const VAULT: &str = "`3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21`";
const HASH: &str = "`9b1f…e07c` (64 hex digits)";
const SEALED: &str = "opaque bytes";

pub static RECORDS: &[Record] = &[
    Record {
        name: "users",
        json: false,
        stored: ACCOUNTS,
        about: "One row per account. The server is not meant to learn the password or any key: it keeps a peppered hash of the login key, which the client derives and the server cannot reverse, and keys wrapped under a key only the password opens.",
        fields: &[
            f("id", "text", VAULT, "The account's id, a UUIDv7; also its vault id, so blobs and commits are filed under it."),
            f("username", "text", "`alex`", "What the user signs in with; unique, ignoring case."),
            f("kdf_salt", "bytes", "16 random bytes", "Handed back by `POST /auth/salt` so the client can derive its master key from the password."),
            f("auth_salt", "bytes", "16 random bytes", "Salt for the stored login hash, so equal login keys hash differently."),
            f("auth_hash", "bytes", "32 bytes", "PBKDF2-HMAC-SHA512 of the peppered login key: what sign-in is checked against."),
            f("hash_iterations", "integer", "`210000`", "The PBKDF2 iterations `auth_hash` was made with, so the count can be raised for new hashes."),
            f("public_key", "bytes", "32 bytes", "The account's X25519 public key, for sealing things to the account."),
            f("wrapped_private_key", "bytes", "72 bytes, sealed", "The X25519 private key, sealed under the password's KEK; returned at sign-in so any device can unwrap it."),
            f("wrapped_vault_key", "bytes", "72 bytes, sealed", "The vault key, sealed under the password's KEK; every blob and commit seal is keyed from it."),
            f("storage_limit_bytes", "integer", "`1099511627776`", "The most stored bytes the account may have; blob writes past it get 507."),
            f("traffic_limit_bytes", "integer", "`536870912000`", "The most bytes a month the account may move; requests past it get 429."),
            f("storage_used_bytes", "integer", "`48318382080`", "Bytes the account stores now, kept up to date so the limit check is one read."),
            f("created_at", "integer", "`1793000000` (Unix seconds)", "When the account was made; shown on the account page."),
        ],
    },
    Record {
        name: "sessions",
        json: false,
        stored: ACCOUNTS,
        about: "One row per signed-in device. The token itself is never stored, only its hash, so a copy of the database cannot sign anyone in.",
        fields: &[
            f("token_hash", "bytes", "32 bytes", "SHA-256 of the bearer token, the lookup key for every authenticated request."),
            f("user_id", "text", VAULT, "Whose session it is."),
            f("created_at", "integer", "`639010000000000000` (.NET ticks)", "Orders a user's sessions so only the newest are kept when there are too many."),
            f("expires_at", "integer", "`1795592000` (Unix seconds)", "When the token stops working; expired rows are removed."),
        ],
    },
    Record {
        name: "recovery",
        json: false,
        stored: ACCOUNTS,
        about: "The account's recovery phrase, at most one row per account. The server is not meant to see the phrase: the client derives a recovery login key and a recovery key from it, sends the first to be hashed like a login key, and wraps the account's keys under the second.",
        fields: &[
            f("user_id", "text", VAULT, "Whose recovery phrase it is."),
            f("auth_salt", "bytes", "16 random bytes", "Salt for the stored recovery hash."),
            f("auth_hash", "bytes", "32 bytes", "PBKDF2-HMAC-SHA512 of the peppered recovery login key: what a recovery is checked against."),
            f("hash_iterations", "integer", "`210000`", "The PBKDF2 iterations `auth_hash` was made with."),
            f("wrapped_private_key", "bytes", "72 bytes, sealed", "The X25519 private key, sealed under the recovery key, so it can be wrapped again under a new password."),
            f("wrapped_vault_key", "bytes", "72 bytes, sealed", "The vault key, sealed under the recovery key; changing the password leaves it as it is."),
            f("created_at", "integer", "`1793000000` (Unix seconds)", "When the phrase was made; shown in Settings."),
        ],
    },
    Record {
        name: "traffic",
        json: false,
        stored: ACCOUNTS,
        about: "Bytes each account moved per month, for the monthly traffic limit.",
        fields: &[
            f("user_id", "text", VAULT, "Whose traffic it is."),
            f("period", "text", "`2026-11`", "The month, in the server's clock (UTC)."),
            f("bytes_in", "integer", "`1073741824`", "Bytes uploaded this month."),
            f("bytes_out", "integer", "`2147483648`", "Bytes downloaded this month."),
        ],
    },
    Record {
        name: "mirror_leases",
        json: false,
        stored: ACCOUNTS,
        about: "Which device is copying the vault to a mirror right now, so two devices never write one mirror at once.",
        fields: &[
            f("user_id", "text", VAULT, "Whose mirror it is."),
            f("mirror_id", "text", "`main`", "Which mirror (the client's slot name)."),
            f("holder", "text", "`dev-7f3a91`", "The device holding the lease, a random id the client picks."),
            f("epoch", "integer", "`4`", "Goes up whenever the lease changes hands, so a device that lost it can tell."),
            f("expires_at", "integer", "`1793000060000` (Unix ms)", "When the lease lapses unless renewed; the server's clock decides."),
        ],
    },
    Record {
        name: "leases",
        json: false,
        stored: ACCOUNTS,
        about: "Leases on background jobs the client defines (such as building an index), so one device does each job while the others wait. The job, device and revision are HMACs under a key from the vault key, so the server cannot tell what the job is.",
        fields: &[
            f("user_id", "text", VAULT, "Whose job it is."),
            f("lease_id", "text", HASH, "Which job: an HMAC of its name."),
            f("holder", "text", HASH, "The device doing it: an HMAC of its id."),
            f("epoch", "integer", "`2`", "Goes up whenever the lease changes hands, so a device that lost it can tell."),
            f("expires_at", "integer", "`1793000060000` (Unix ms)", "When the lease lapses unless renewed."),
            f("active_revision", "text", HASH, "An HMAC of the input the holder is working from, so a renewal for a different one starts over."),
            f("completed_revision", "text, optional", HASH, "The last input revision the job finished, so no device repeats it."),
            f("completed_at", "integer, optional", "`1793000120000` (Unix ms)", "When it finished."),
        ],
    },
    Record {
        name: "mirrors",
        json: false,
        stored: ACCOUNTS,
        about: "Each mirror's settings (bucket, credentials), sealed by the client so the server cannot read them, and kept here so every device sees the same mirrors.",
        fields: &[
            f("user_id", "text", VAULT, "Whose mirror it is."),
            f("slot", "text", "`main`", "The mirror's name, chosen by the client."),
            f("version", "integer", "`3`", "Goes up with each change, so a device writing an old copy is refused."),
            f("sealed", "bytes", SEALED, "The settings, sealed under the vault key."),
            f("updated_at", "integer", "`1793000000000` (Unix ms)", "When they last changed; orders the list."),
        ],
    },
    Record {
        name: "shares",
        json: false,
        stored: ACCOUNTS,
        about: "Share links. The shared content is a bundle sealed under a key only the link carries, kept as a file beside the blobs; the row holds sizes, limits and the owner's sealed notes.",
        fields: &[
            f("id", "text", "`4d8e0c2b9a7f41e3b6c5d0a1f2e3b4c5`", "The link's id, 32 random hex digits."),
            f("user_id", "text", VAULT, "The owner, who may change or delete it."),
            f("version", "integer", "`2`", "Which bundle file is current; goes up with each change, and a write naming an old one is refused."),
            f("bundle_length", "integer", "`18432`", "The bundle's size, served before its bytes."),
            f("owner_sealed", "bytes", SEALED, "The owner's notes about the link (what it shares, its key), sealed under the vault key, so the owner's devices can list their links."),
            f("contribute_token_hash", "bytes, optional", "32 bytes", "SHA-256 of the token that lets link holders add files; none when they may not."),
            f("max_files", "integer", "`50`", "How many files contributors may add; 0 for none."),
            f("max_bytes", "integer", "`1073741824`", "How many bytes contributors may add."),
            f("files_used", "integer", "`12`", "Files added so far, against `max_files`."),
            f("bytes_used", "integer", "`48234496`", "Bytes added so far, against `max_bytes`."),
            f("expires_at", "integer, optional", "`1795592000000` (Unix ms)", "When the link stops working; none for never."),
            f("created_at", "integer", "`1793000000000` (Unix ms)", "When it was made."),
            f("updated_at", "integer", "`1793000000000` (Unix ms)", "When it last changed."),
        ],
    },
    Record {
        name: "share_blobs",
        json: false,
        stored: ACCOUNTS,
        about: "The blobs a share link may read: the link reads nothing else in the vault.",
        fields: &[
            f("share_id", "text", "`4d8e0c2b9a7f41e3b6c5d0a1f2e3b4c5`", "The link."),
            f("hash", "text", HASH, "A blob it may read."),
        ],
    },
    Record {
        name: "share_inbox",
        json: false,
        stored: ACCOUNTS,
        about: "Files added through a share link, waiting for the owner's device to take them into the library.",
        fields: &[
            f("share_id", "text", "`4d8e0c2b9a7f41e3b6c5d0a1f2e3b4c5`", "The link it came through."),
            f("hash", "text", HASH, "The added blob (sealed by the contributor)."),
            f("size", "integer", "`2483721`", "Its size, counted against the link's limits."),
            f("meta", "bytes", SEALED, "The contributor's note (file name, size), sealed under the link's key."),
            f("created_at", "integer", "`1793000000000` (Unix ms)", "When it arrived; orders the inbox."),
        ],
    },
    Record {
        name: "daily_egress",
        json: false,
        stored: ACCOUNTS,
        about: "One row: the whole server's outgoing bytes today, for `DailyTraffic:LimitBytes`.",
        fields: &[
            f("id", "integer", "`1`", "Always 1; there is one row."),
            f("day", "text", "`2026-11-10`", "The day `bytes` counts (UTC); a new day starts from 0."),
            f("bytes", "integer", "`53687091200`", "Bytes sent today, by every instance together."),
        ],
    },
    Record {
        name: "commits",
        json: false,
        stored: POSTGRES,
        about: "Each vault's commit history: every version of the vault's encrypted tree, in order.",
        fields: &[
            f("vault", "text", VAULT, "Whose history it is."),
            f("ordinal", "integer", "`1842`", "The commit's place in the history, from 0."),
            f("root_hash", "text", HASH, "The root blob of that version's tree, indexed so a rollback can find it."),
            f("head", "boolean", "`true`", "Whether no later commit names it as a parent, so `/heads` is one indexed read."),
            f("record", "text (JSON)", "a [commit record](#commit-record)", "The commit as clients read it."),
        ],
    },
    Record {
        name: "index_pointers",
        json: false,
        stored: POSTGRES,
        about: "Where each vault-wide index the client keeps as an encrypted tree is (which blobs are still referenced, which were purged), so a device can pick up another's work.",
        fields: &[
            f("vault", "text", VAULT, "Whose index it is."),
            f("name", "text", "`refs.v1`", "Which index."),
            f("pointer", "text (JSON)", "an [index pointer](#index-pointer)", "Where it is and what it covers."),
        ],
    },
    Record {
        name: "deletions",
        json: false,
        stored: POSTGRES,
        about: "Each permanent deletion in a vault, so commits built before one are refused.",
        fields: &[
            f("vault", "text", VAULT, "Which vault."),
            f("epoch", "integer", "`3`", "The deletion's number, from 1; commits carry the epoch they were built against."),
            f("ts", "text", "`2026-11-10T09:30:00+00:00`", "When it happened."),
            f("blobs", "integer", "`214`", "How many blobs it removed."),
            f("bytes", "integer", "`734003200`", "How many bytes it freed, for the account's usage."),
        ],
    },
    Record {
        name: "blob_vaults",
        json: false,
        stored: "Postgres; the files backend keeps it in `packs.db` `meta` (below)",
        about: "One row per vault with a blob index.",
        fields: &[
            f("vault", "text", VAULT, "Which vault."),
            f("loose_indexed", "boolean", "`true`", "Whether every loose blob file has been recorded, so lookups can trust the index."),
        ],
    },
    Record {
        name: "blob_packs",
        json: false,
        stored: "Postgres; the files backend keeps it in `packs.db` `packs` (below)",
        about: "Pack files: many small blobs written as one file, so storage holds fewer, larger objects.",
        fields: &[
            f("id", "integer", "`57`", "A short id for blob rows to name the pack by."),
            f("vault", "text", VAULT, "Whose pack it is."),
            f("hash", "bytes", "32 bytes", "The pack's name: BLAKE3 of its bytes."),
        ],
    },
    Record {
        name: "blob_index",
        json: false,
        stored: "Postgres; the files backend keeps it in `packs.db` `blobs` (below)",
        about: "Where each packed or staged blob is.",
        fields: &[
            f("vault", "text", VAULT, "Whose blob it is."),
            f("hash", "bytes", "32 bytes", "The blob's name: BLAKE3 of its (encrypted) bytes."),
            f("length", "integer", "`65536`", "Its size, for usage and ranged reads."),
            f("pack", "integer, optional", "`57`", "The pack holding it; none while it is staged."),
            f("pack_offset", "integer, optional", "`1048576`", "Where in the pack it starts."),
        ],
    },
    Record {
        name: "blob_staged",
        json: false,
        stored: "Postgres; the files backend keeps it in `packs.db` `staged` (below)",
        about: "Small blobs waiting for enough company to fill a pack.",
        fields: &[
            f("vault", "text", VAULT, "Whose blob it is."),
            f("hash", "bytes", "32 bytes", "The blob's name."),
            f("bytes", "bytes", SEALED, "The blob itself, encrypted by the client, until it is packed."),
            f("staged_at", "integer", "`1793000000` (Unix seconds)", "When it arrived, so a pack is written once the oldest has waited long enough."),
        ],
    },
    Record {
        name: "blob_loose",
        json: false,
        stored: "Postgres; the files backend keeps it in `packs.db` `loose` (below)",
        about: "Large blobs stored as files of their own.",
        fields: &[
            f("vault", "text", VAULT, "Whose blob it is."),
            f("hash", "bytes", "32 bytes", "The blob's name, which is also its file's name."),
            f("length", "integer", "`8388608`", "Its size, for usage without reading the file."),
        ],
    },
    Record {
        name: "packs",
        json: false,
        stored: PACKS,
        about: "The files backend's `blob_packs`.",
        fields: &[
            f("id", "integer", "`57`", "A short id for `blobs` rows to name the pack by."),
            f("hash", "bytes", "32 bytes", "The pack's name: BLAKE3 of its bytes."),
        ],
    },
    Record {
        name: "blobs",
        json: false,
        stored: PACKS,
        about: "The files backend's `blob_index`.",
        fields: &[
            f("hash", "bytes", "32 bytes", "The blob's name: BLAKE3 of its (encrypted) bytes."),
            f("length", "integer", "`65536`", "Its size, for usage and ranged reads."),
            f("pack", "integer, optional", "`57`", "The pack holding it; none while it is staged."),
            f("offset", "integer, optional", "`1048576`", "Where in the pack it starts."),
        ],
    },
    Record {
        name: "staged",
        json: false,
        stored: PACKS,
        about: "The files backend's `blob_staged`.",
        fields: &[
            f("hash", "bytes", "32 bytes", "The blob's name."),
            f("bytes", "bytes", SEALED, "The blob itself, encrypted by the client, until it is packed."),
            f("staged_at", "integer", "`1793000000` (Unix seconds)", "When it arrived, so a pack is written once the oldest has waited long enough."),
        ],
    },
    Record {
        name: "loose",
        json: false,
        stored: PACKS,
        about: "The files backend's `blob_loose`.",
        fields: &[
            f("hash", "bytes", "32 bytes", "The blob's name, which is also its file's name."),
            f("length", "integer", "`8388608`", "Its size, for usage without reading the file."),
        ],
    },
    Record {
        name: "meta",
        json: false,
        stored: PACKS,
        about: "Facts about the vault's index; today only `loose_indexed`, the files backend's `blob_vaults`.",
        fields: &[
            f("key", "text", "`loose_indexed`", "Which fact."),
            f("value", "text", "`1`", "Its value."),
        ],
    },
    Record {
        name: "Commit record",
        json: true,
        stored: "a line of `<Root>/<vault>/commits.log` (files), or `commits.record` (Postgres)",
        about: "One commit. Clients check `seal` (see [Protocol](protocol.md#commits)), so the server cannot reorder, drop or forge commits unnoticed.",
        fields: &[
            f("ts", "text", "`2026-11-10T09:30:00.12+00:00`", "When the server accepted it; shown in the history."),
            f("root_hash", "text", HASH, "The root blob of the version's tree."),
            f("parents", "list of text, optional", "`[\"5c0d…a913\"]`", "The root hashes it was built on; two for a merge."),
            f("seq", "integer", "`1842`", "Goes up by one per commit, so a dropped commit shows."),
            f("prev", "text, optional", "`\"7e21…40bd\"`", "The previous commit's seal, chaining them."),
            f("seal", "text, optional", "`\"c4a9…1f02\"`", "HMAC over the fields above under a key from the vault key."),
            f("note", "text, optional", "`\"a1b2…\"` (hex)", "What the commit did (such as photos added), sealed by the client, so the history can say it without the server reading it."),
        ],
    },
    Record {
        name: "Index pointer",
        json: true,
        stored: "`<Root>/<vault>/indexes/<name>.json` (files), or `index_pointers.pointer` (Postgres)",
        about: "Where one derived index is; replaced by compare-and-swap on `version`.",
        fields: &[
            f("version", "integer", "`12`", "Goes up with each replacement, so two devices cannot overwrite each other."),
            f("covers_n", "integer", "`1842`", "How many commits the index includes; never goes down."),
            f("covers_root", "text", HASH, "The root hash of the newest commit it includes."),
            f("root_hash", "text", HASH, "The index's own root blob."),
            f("seal", "text", "`\"c4a9…1f02\"`", "HMAC by the client over the above, so a forged pointer is refused."),
        ],
    },
    Record {
        name: "Deletion record",
        json: true,
        stored: "a line of `<Root>/<vault>/deletes.log` (files); Postgres uses the `deletions` table",
        about: "One permanent deletion.",
        fields: &[
            f("epoch", "integer", "`3`", "The deletion's number, from 1; commits carry the epoch they were built against."),
            f("ts", "text", "`2026-11-10T09:30:00+00:00`", "When it happened."),
            f("blobs", "integer", "`214`", "How many blobs it removed."),
            f("bytes", "integer", "`734003200`", "How many bytes it freed."),
        ],
    },
];

fn anchor(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

pub fn markdown() -> String {
    let mut out = String::from(
        "<!-- Generated from backend/bunkerli-server/src/records.rs by scripts/generate-format-docs.sh: do not edit. -->\n\n# Server records\n\n\
         What the server is meant to keep outside the blobs, as designed. Bunkerli is experimental and unreviewed, and this page is not a \
         guarantee ([Status and disclaimer](disclaimer.md)). Blobs (files, thumbnails, folder trees, indexes), pack files and share bundles are \
         encrypted by the client and opaque to the server; their formats are in [Stored formats](formats.md). What is below is the metadata \
         the server needs to run accounts, limits, leases, links and the commit history. It is not meant to hold file names, photo details, \
         locations or people: where a record needs the client's own data it is sealed under a key the server does not have.\n\n\
         The server runs on files (SQLite under `Storage:Root`) or on Postgres; both keep the same records.\n\n\
         | Record | Kind | Stored in |\n| --- | --- | --- |\n",
    );
    for r in RECORDS {
        let kind = if r.json { "JSON" } else { "table" };
        out += &format!("| [{}](#{}) | {kind} | {} |\n", r.name, anchor(r.name), r.stored);
    }
    for r in RECORDS {
        out += &format!("\n## {}\n\n{}\n\nStored in {}.\n\n", r.name, r.about, r.stored);
        out += &format!("| {} | Type | Example | Why |\n| --- | --- | --- | --- |\n", if r.json { "Field" } else { "Column" });
        for field in r.fields {
            out += &format!("| `{}` | {} | {} | {} |\n", field.name, field.kind, field.example, field.why);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;

    use super::*;

    fn page() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/server-records.md")
    }

    #[test]
    fn the_page_is_current() {
        let made = markdown();
        if std::env::var_os("UPDATE_FORMAT_DOCS").is_some() {
            std::fs::write(page(), &made).unwrap();
            return;
        }
        let current = std::fs::read_to_string(page()).unwrap_or_default();
        assert!(current == made, "docs/server-records.md is out of date: run scripts/generate-format-docs.sh");
    }

    /// Each `CREATE TABLE` in `sql` and its columns.
    fn tables(sql: &str) -> BTreeMap<String, BTreeSet<String>> {
        let mut found = BTreeMap::new();
        for part in sql.split("CREATE TABLE IF NOT EXISTS ").skip(1) {
            let (name, rest) = part.split_once('(').unwrap();
            let mut depth = 1;
            let end = rest
                .char_indices()
                .find(|&(_, c)| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth == 0
                })
                .unwrap()
                .0;
            let (mut columns, mut piece, mut depth) = (BTreeSet::new(), String::new(), 0);
            for c in rest[..end].chars().chain([',']) {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    ',' if depth == 0 => {
                        let first = piece.split_whitespace().next().unwrap_or_default().to_string();
                        if !first.is_empty() && !["PRIMARY", "UNIQUE", "CHECK", "FOREIGN"].contains(&first.as_str()) {
                            columns.insert(first);
                        }
                        piece.clear();
                        continue;
                    }
                    _ => {}
                }
                piece.push(c);
            }
            found.insert(name.trim().to_string(), columns);
        }
        found
    }

    fn described(name: &str, json: bool) -> BTreeSet<String> {
        let record = RECORDS.iter().find(|r| r.name == name && r.json == json).unwrap_or_else(|| panic!("{name} is not described in records.rs"));
        record.fields.iter().map(|f| f.name.to_string()).collect()
    }

    #[test]
    fn every_table_and_column_is_described() {
        let mut seen = BTreeSet::new();
        for schema in [crate::db::SCHEMA, crate::pg::SCHEMA, crate::pack_index::SCHEMA] {
            let found = tables(schema);
            assert!(!found.is_empty());
            for (table, columns) in found {
                assert_eq!(columns, described(&table, false), "{table}: columns and records.rs differ");
                seen.insert(table);
            }
        }
        for r in RECORDS.iter().filter(|r| !r.json) {
            assert!(seen.contains(r.name), "records.rs describes {}, which no schema creates", r.name);
        }
    }

    fn keys(value: impl serde::Serialize) -> BTreeSet<String> {
        serde_json::to_value(value).unwrap().as_object().unwrap().keys().cloned().collect()
    }

    #[test]
    fn every_json_field_is_described() {
        let some = || Some("x".to_string());
        let commit = crate::commits::CommitRecord {
            ts: String::new(),
            root_hash: String::new(),
            parents: Some(vec![]),
            seq: 0,
            prev: some(),
            seal: some(),
            note: some(),
        };
        let pointer = crate::pointers::IndexPointer { version: 0, covers_n: 0, covers_root: String::new(), root_hash: String::new(), seal: String::new() };
        let deletion = crate::deletions::DeletionRecord { epoch: 0, ts: String::new(), blobs: 0, bytes: 0 };
        assert_eq!(keys(commit), described("Commit record", true));
        assert_eq!(keys(pointer), described("Index pointer", true));
        assert_eq!(keys(deletion), described("Deletion record", true));
    }

    #[test]
    fn every_field_has_an_example_and_a_reason() {
        for r in RECORDS {
            assert!(!r.fields.is_empty() && !r.about.is_empty(), "{}", r.name);
            for field in r.fields {
                assert!(!field.kind.is_empty() && !field.example.is_empty() && !field.why.is_empty(), "{} {}", r.name, field.name);
            }
        }
    }
}
