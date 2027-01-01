<!-- Generated from backend/bunkerli-server/src/records.rs by scripts/generate-format-docs.sh: do not edit. -->

# Server records

What the server is meant to keep outside the blobs, as designed. Bunkerli is experimental and unreviewed, and this page is not a guarantee ([Status and disclaimer](disclaimer.md)). Blobs (files, thumbnails, folder trees, indexes), pack files and share bundles are encrypted by the client and opaque to the server; their formats are in [Stored formats](formats.md). What is below is the metadata the server needs to run accounts, limits, leases, links and the commit history. It is not meant to hold file names, photo details, locations or people: where a record needs the client's own data it is sealed under a key the server does not have.

The server runs on files (SQLite under `Storage:Root`) or on Postgres; both keep the same records.

| Record | Kind | Stored in |
| --- | --- | --- |
| [users](#users) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [sessions](#sessions) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [recovery](#recovery) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [traffic](#traffic) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [mirror_leases](#mirror_leases) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [leases](#leases) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [mirrors](#mirrors) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [shares](#shares) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [share_blobs](#share_blobs) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [share_inbox](#share_inbox) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [daily_egress](#daily_egress) | table | `<Root>/.accounts/accounts.db` (SQLite), or Postgres |
| [commits](#commits) | table | Postgres; the files backend keeps the same in files (below) |
| [index_pointers](#index_pointers) | table | Postgres; the files backend keeps the same in files (below) |
| [deletions](#deletions) | table | Postgres; the files backend keeps the same in files (below) |
| [blob_vaults](#blob_vaults) | table | Postgres; the files backend keeps it in `packs.db` `meta` (below) |
| [blob_packs](#blob_packs) | table | Postgres; the files backend keeps it in `packs.db` `packs` (below) |
| [blob_index](#blob_index) | table | Postgres; the files backend keeps it in `packs.db` `blobs` (below) |
| [blob_staged](#blob_staged) | table | Postgres; the files backend keeps it in `packs.db` `staged` (below) |
| [blob_loose](#blob_loose) | table | Postgres; the files backend keeps it in `packs.db` `loose` (below) |
| [packs](#packs) | table | `<Root>/<vault>/packs.db` (SQLite, one per vault) |
| [blobs](#blobs) | table | `<Root>/<vault>/packs.db` (SQLite, one per vault) |
| [staged](#staged) | table | `<Root>/<vault>/packs.db` (SQLite, one per vault) |
| [loose](#loose) | table | `<Root>/<vault>/packs.db` (SQLite, one per vault) |
| [meta](#meta) | table | `<Root>/<vault>/packs.db` (SQLite, one per vault) |
| [Commit record](#commit-record) | JSON | a line of `<Root>/<vault>/commits.log` (files), or `commits.record` (Postgres) |
| [Index pointer](#index-pointer) | JSON | `<Root>/<vault>/indexes/<name>.json` (files), or `index_pointers.pointer` (Postgres) |
| [Deletion record](#deletion-record) | JSON | a line of `<Root>/<vault>/deletes.log` (files); Postgres uses the `deletions` table |

## users

One row per account. The server is not meant to learn the password or any key: it keeps a peppered hash of the login key, which the client derives and the server cannot reverse, and keys wrapped under a key only the password opens.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | The account's id, a UUIDv7; also its vault id, so blobs and commits are filed under it. |
| `username` | text | `alex` | What the user signs in with; unique, ignoring case. |
| `kdf_salt` | bytes | 16 random bytes | Handed back by `POST /auth/salt` so the client can derive its master key from the password. |
| `auth_salt` | bytes | 16 random bytes | Salt for the stored login hash, so equal login keys hash differently. |
| `auth_hash` | bytes | 32 bytes | PBKDF2-HMAC-SHA512 of the peppered login key: what sign-in is checked against. |
| `hash_iterations` | integer | `210000` | The PBKDF2 iterations `auth_hash` was made with, so the count can be raised for new hashes. |
| `public_key` | bytes | 32 bytes | The account's X25519 public key, for sealing things to the account. |
| `wrapped_private_key` | bytes | 72 bytes, sealed | The X25519 private key, sealed under the password's KEK; returned at sign-in so any device can unwrap it. |
| `wrapped_vault_key` | bytes | 72 bytes, sealed | The vault key, sealed under the password's KEK; every blob and commit seal is keyed from it. |
| `storage_limit_bytes` | integer | `1099511627776` | The most stored bytes the account may have; blob writes past it get 507. |
| `traffic_limit_bytes` | integer | `536870912000` | The most bytes a month the account may move; requests past it get 429. |
| `storage_used_bytes` | integer | `48318382080` | Bytes the account stores now, kept up to date so the limit check is one read. |
| `created_at` | integer | `1793000000` (Unix seconds) | When the account was made; shown on the account page. |

## sessions

One row per signed-in device. The token itself is never stored, only its hash, so a copy of the database cannot sign anyone in.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `token_hash` | bytes | 32 bytes | SHA-256 of the bearer token, the lookup key for every authenticated request. |
| `user_id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose session it is. |
| `created_at` | integer | `639010000000000000` (.NET ticks) | Orders a user's sessions so only the newest are kept when there are too many. |
| `expires_at` | integer | `1795592000` (Unix seconds) | When the token stops working; expired rows are removed. |

## recovery

The account's recovery phrase, at most one row per account. The server is not meant to see the phrase: the client derives a recovery login key and a recovery key from it, sends the first to be hashed like a login key, and wraps the account's keys under the second.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `user_id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose recovery phrase it is. |
| `auth_salt` | bytes | 16 random bytes | Salt for the stored recovery hash. |
| `auth_hash` | bytes | 32 bytes | PBKDF2-HMAC-SHA512 of the peppered recovery login key: what a recovery is checked against. |
| `hash_iterations` | integer | `210000` | The PBKDF2 iterations `auth_hash` was made with. |
| `wrapped_private_key` | bytes | 72 bytes, sealed | The X25519 private key, sealed under the recovery key, so it can be wrapped again under a new password. |
| `wrapped_vault_key` | bytes | 72 bytes, sealed | The vault key, sealed under the recovery key; changing the password leaves it as it is. |
| `created_at` | integer | `1793000000` (Unix seconds) | When the phrase was made; shown in Settings. |

## traffic

Bytes each account moved per month, for the monthly traffic limit.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `user_id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose traffic it is. |
| `period` | text | `2026-11` | The month, in the server's clock (UTC). |
| `bytes_in` | integer | `1073741824` | Bytes uploaded this month. |
| `bytes_out` | integer | `2147483648` | Bytes downloaded this month. |

## mirror_leases

Which device is copying the vault to a mirror right now, so two devices never write one mirror at once.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `user_id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose mirror it is. |
| `mirror_id` | text | `main` | Which mirror (the client's slot name). |
| `holder` | text | `dev-7f3a91` | The device holding the lease, a random id the client picks. |
| `epoch` | integer | `4` | Goes up whenever the lease changes hands, so a device that lost it can tell. |
| `expires_at` | integer | `1793000060000` (Unix ms) | When the lease lapses unless renewed; the server's clock decides. |

## leases

Leases on background jobs the client defines (such as building an index), so one device does each job while the others wait. The job, device and revision are HMACs under a key from the vault key, so the server cannot tell what the job is.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `user_id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose job it is. |
| `lease_id` | text | `9b1f…e07c` (64 hex digits) | Which job: an HMAC of its name. |
| `holder` | text | `9b1f…e07c` (64 hex digits) | The device doing it: an HMAC of its id. |
| `epoch` | integer | `2` | Goes up whenever the lease changes hands, so a device that lost it can tell. |
| `expires_at` | integer | `1793000060000` (Unix ms) | When the lease lapses unless renewed. |
| `active_revision` | text | `9b1f…e07c` (64 hex digits) | An HMAC of the input the holder is working from, so a renewal for a different one starts over. |
| `completed_revision` | text, optional | `9b1f…e07c` (64 hex digits) | The last input revision the job finished, so no device repeats it. |
| `completed_at` | integer, optional | `1793000120000` (Unix ms) | When it finished. |

## mirrors

Each mirror's settings (bucket, credentials), sealed by the client so the server cannot read them, and kept here so every device sees the same mirrors.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `user_id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose mirror it is. |
| `slot` | text | `main` | The mirror's name, chosen by the client. |
| `version` | integer | `3` | Goes up with each change, so a device writing an old copy is refused. |
| `sealed` | bytes | opaque bytes | The settings, sealed under the vault key. |
| `updated_at` | integer | `1793000000000` (Unix ms) | When they last changed; orders the list. |

## shares

Share links. The shared content is a bundle sealed under a key only the link carries, kept as a file beside the blobs; the row holds sizes, limits and the owner's sealed notes.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `id` | text | `4d8e0c2b9a7f41e3b6c5d0a1f2e3b4c5` | The link's id, 32 random hex digits. |
| `user_id` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | The owner, who may change or delete it. |
| `version` | integer | `2` | Which bundle file is current; goes up with each change, and a write naming an old one is refused. |
| `bundle_length` | integer | `18432` | The bundle's size, served before its bytes. |
| `owner_sealed` | bytes | opaque bytes | The owner's notes about the link (what it shares, its key), sealed under the vault key, so the owner's devices can list their links. |
| `contribute_token_hash` | bytes, optional | 32 bytes | SHA-256 of the token that lets link holders add files; none when they may not. |
| `max_files` | integer | `50` | How many files contributors may add; 0 for none. |
| `max_bytes` | integer | `1073741824` | How many bytes contributors may add. |
| `files_used` | integer | `12` | Files added so far, against `max_files`. |
| `bytes_used` | integer | `48234496` | Bytes added so far, against `max_bytes`. |
| `expires_at` | integer, optional | `1795592000000` (Unix ms) | When the link stops working; none for never. |
| `created_at` | integer | `1793000000000` (Unix ms) | When it was made. |
| `updated_at` | integer | `1793000000000` (Unix ms) | When it last changed. |

## share_blobs

The blobs a share link may read: the link reads nothing else in the vault.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `share_id` | text | `4d8e0c2b9a7f41e3b6c5d0a1f2e3b4c5` | The link. |
| `hash` | text | `9b1f…e07c` (64 hex digits) | A blob it may read. |

## share_inbox

Files added through a share link, waiting for the owner's device to take them into the library.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `share_id` | text | `4d8e0c2b9a7f41e3b6c5d0a1f2e3b4c5` | The link it came through. |
| `hash` | text | `9b1f…e07c` (64 hex digits) | The added blob (sealed by the contributor). |
| `size` | integer | `2483721` | Its size, counted against the link's limits. |
| `meta` | bytes | opaque bytes | The contributor's note (file name, size), sealed under the link's key. |
| `created_at` | integer | `1793000000000` (Unix ms) | When it arrived; orders the inbox. |

## daily_egress

One row: the whole server's outgoing bytes today, for `DailyTraffic:LimitBytes`.

Stored in `<Root>/.accounts/accounts.db` (SQLite), or Postgres.

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `id` | integer | `1` | Always 1; there is one row. |
| `day` | text | `2026-11-10` | The day `bytes` counts (UTC); a new day starts from 0. |
| `bytes` | integer | `53687091200` | Bytes sent today, by every instance together. |

## commits

Each vault's commit history: every version of the vault's encrypted tree, in order.

Stored in Postgres; the files backend keeps the same in files (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose history it is. |
| `ordinal` | integer | `1842` | The commit's place in the history, from 0. |
| `root_hash` | text | `9b1f…e07c` (64 hex digits) | The root blob of that version's tree, indexed so a rollback can find it. |
| `head` | boolean | `true` | Whether no later commit names it as a parent, so `/heads` is one indexed read. |
| `record` | text (JSON) | a [commit record](#commit-record) | The commit as clients read it. |

## index_pointers

Where each vault-wide index the client keeps as an encrypted tree is (which blobs are still referenced, which were purged), so a device can pick up another's work.

Stored in Postgres; the files backend keeps the same in files (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose index it is. |
| `name` | text | `refs.v1` | Which index. |
| `pointer` | text (JSON) | an [index pointer](#index-pointer) | Where it is and what it covers. |

## deletions

Each permanent deletion in a vault, so commits built before one are refused.

Stored in Postgres; the files backend keeps the same in files (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Which vault. |
| `epoch` | integer | `3` | The deletion's number, from 1; commits carry the epoch they were built against. |
| `ts` | text | `2026-11-10T09:30:00+00:00` | When it happened. |
| `blobs` | integer | `214` | How many blobs it removed. |
| `bytes` | integer | `734003200` | How many bytes it freed, for the account's usage. |

## blob_vaults

One row per vault with a blob index.

Stored in Postgres; the files backend keeps it in `packs.db` `meta` (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Which vault. |
| `loose_indexed` | boolean | `true` | Whether every loose blob file has been recorded, so lookups can trust the index. |

## blob_packs

Pack files: many small blobs written as one file, so storage holds fewer, larger objects.

Stored in Postgres; the files backend keeps it in `packs.db` `packs` (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `id` | integer | `57` | A short id for blob rows to name the pack by. |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose pack it is. |
| `hash` | bytes | 32 bytes | The pack's name: BLAKE3 of its bytes. |

## blob_index

Where each packed or staged blob is.

Stored in Postgres; the files backend keeps it in `packs.db` `blobs` (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose blob it is. |
| `hash` | bytes | 32 bytes | The blob's name: BLAKE3 of its (encrypted) bytes. |
| `length` | integer | `65536` | Its size, for usage and ranged reads. |
| `pack` | integer, optional | `57` | The pack holding it; none while it is staged. |
| `pack_offset` | integer, optional | `1048576` | Where in the pack it starts. |

## blob_staged

Small blobs waiting for enough company to fill a pack.

Stored in Postgres; the files backend keeps it in `packs.db` `staged` (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose blob it is. |
| `hash` | bytes | 32 bytes | The blob's name. |
| `bytes` | bytes | opaque bytes | The blob itself, encrypted by the client, until it is packed. |
| `staged_at` | integer | `1793000000` (Unix seconds) | When it arrived, so a pack is written once the oldest has waited long enough. |

## blob_loose

Large blobs stored as files of their own.

Stored in Postgres; the files backend keeps it in `packs.db` `loose` (below).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `vault` | text | `3f2c9a1e-7b44-7d10-9c2e-5a8f0b6d4e21` | Whose blob it is. |
| `hash` | bytes | 32 bytes | The blob's name, which is also its file's name. |
| `length` | integer | `8388608` | Its size, for usage without reading the file. |

## packs

The files backend's `blob_packs`.

Stored in `<Root>/<vault>/packs.db` (SQLite, one per vault).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `id` | integer | `57` | A short id for `blobs` rows to name the pack by. |
| `hash` | bytes | 32 bytes | The pack's name: BLAKE3 of its bytes. |

## blobs

The files backend's `blob_index`.

Stored in `<Root>/<vault>/packs.db` (SQLite, one per vault).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `hash` | bytes | 32 bytes | The blob's name: BLAKE3 of its (encrypted) bytes. |
| `length` | integer | `65536` | Its size, for usage and ranged reads. |
| `pack` | integer, optional | `57` | The pack holding it; none while it is staged. |
| `offset` | integer, optional | `1048576` | Where in the pack it starts. |

## staged

The files backend's `blob_staged`.

Stored in `<Root>/<vault>/packs.db` (SQLite, one per vault).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `hash` | bytes | 32 bytes | The blob's name. |
| `bytes` | bytes | opaque bytes | The blob itself, encrypted by the client, until it is packed. |
| `staged_at` | integer | `1793000000` (Unix seconds) | When it arrived, so a pack is written once the oldest has waited long enough. |

## loose

The files backend's `blob_loose`.

Stored in `<Root>/<vault>/packs.db` (SQLite, one per vault).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `hash` | bytes | 32 bytes | The blob's name, which is also its file's name. |
| `length` | integer | `8388608` | Its size, for usage without reading the file. |

## meta

Facts about the vault's index; today only `loose_indexed`, the files backend's `blob_vaults`.

Stored in `<Root>/<vault>/packs.db` (SQLite, one per vault).

| Column | Type | Example | Why |
| --- | --- | --- | --- |
| `key` | text | `loose_indexed` | Which fact. |
| `value` | text | `1` | Its value. |

## Commit record

One commit. Clients check `seal` (see [Protocol](protocol.md#commits)), so the server cannot reorder, drop or forge commits unnoticed.

Stored in a line of `<Root>/<vault>/commits.log` (files), or `commits.record` (Postgres).

| Field | Type | Example | Why |
| --- | --- | --- | --- |
| `ts` | text | `2026-11-10T09:30:00.12+00:00` | When the server accepted it; shown in the history. |
| `root_hash` | text | `9b1f…e07c` (64 hex digits) | The root blob of the version's tree. |
| `parents` | list of text, optional | `["5c0d…a913"]` | The root hashes it was built on; two for a merge. |
| `seq` | integer | `1842` | Goes up by one per commit, so a dropped commit shows. |
| `prev` | text, optional | `"7e21…40bd"` | The previous commit's seal, chaining them. |
| `seal` | text, optional | `"c4a9…1f02"` | HMAC over the fields above under a key from the vault key. |
| `note` | text, optional | `"a1b2…"` (hex) | What the commit did (such as photos added), sealed by the client, so the history can say it without the server reading it. |

## Index pointer

Where one derived index is; replaced by compare-and-swap on `version`.

Stored in `<Root>/<vault>/indexes/<name>.json` (files), or `index_pointers.pointer` (Postgres).

| Field | Type | Example | Why |
| --- | --- | --- | --- |
| `version` | integer | `12` | Goes up with each replacement, so two devices cannot overwrite each other. |
| `covers_n` | integer | `1842` | How many commits the index includes; never goes down. |
| `covers_root` | text | `9b1f…e07c` (64 hex digits) | The root hash of the newest commit it includes. |
| `root_hash` | text | `9b1f…e07c` (64 hex digits) | The index's own root blob. |
| `seal` | text | `"c4a9…1f02"` | HMAC by the client over the above, so a forged pointer is refused. |

## Deletion record

One permanent deletion.

Stored in a line of `<Root>/<vault>/deletes.log` (files); Postgres uses the `deletions` table.

| Field | Type | Example | Why |
| --- | --- | --- | --- |
| `epoch` | integer | `3` | The deletion's number, from 1; commits carry the epoch they were built against. |
| `ts` | text | `2026-11-10T09:30:00+00:00` | When it happened. |
| `blobs` | integer | `214` | How many blobs it removed. |
| `bytes` | integer | `734003200` | How many bytes it freed. |
