# Protocol and formats

A summary of the wire protocol and stored formats as designed. It may lag behind the code and can change without notice. It is here for interoperability: reading your own data, or writing a tool that talks to a Bunkerli server. Bunkerli's own code may be reused or ported for noncommercial purposes only, under its license. All hex is lowercase. The label `truhe` in the key derivations is an earlier name of the project.

## Keys

| Value | Derivation |
| --- | --- |
| master | Argon2id(password, `kdf_salt`, m = 64 MiB, t = 3, p = 1, 32 bytes) |
| login key | HKDF-SHA256(master, info `truhe/account/login-key/v1`, 32 bytes) |
| KEK | HKDF-SHA256(master, info `truhe/account/kek/v1`, 32 bytes) |
| wrapped key | nonce (24) ‖ ciphertext (32) ‖ tag (16): XChaCha20-Poly1305 of the raw key under the KEK |
| chain key | HKDF-SHA256(vault key, info `truhe-commit-chain-key-v1`, 32 bytes) |

The server stores two wrapped keys per account: the X25519 private key and the vault key (and the same two again for a recovery phrase). The other fields it is meant to keep: [Server records](server-records.md).

## Accounts

| Request | Body → answer |
| --- | --- |
| `POST /auth/salt` | `{username}` → `{kdf_salt_hex}` (unknown names get a stable decoy) |
| `POST /auth/register` | `{username, kdf_salt_hex, login_key_hex, public_key_hex, wrapped_private_key_hex, wrapped_vault_key_hex, invite_code?}` → session |
| `POST /auth/login` | `{username, login_key_hex}` → session, or 401 / 429 |
| `POST /auth/recover` | `{username, recovery_login_key_hex}` → `{wrapped_private_key_hex, wrapped_vault_key_hex}` (wrapped under the recovery key), or 401 / 429 |
| `POST /auth/recover/password` | `{username, recovery_login_key_hex, new_login_key_hex, kdf_salt_hex, wrapped_private_key_hex, wrapped_vault_key_hex}` → session; every other session ends, or 401 / 429 |
| `POST /auth/logout` | → 204 |
| `GET /account` | → id, username, `recovery_created_at` (Unix seconds or null), storage and traffic usage and limits |
| `GET /account/keys` | → id, username, `kdf_salt_hex`, `public_key_hex`, `wrapped_private_key_hex`, `wrapped_vault_key_hex`, and `recovery: {wrapped_private_key_hex, wrapped_vault_key_hex}` when there is a recovery phrase |
| `POST /account/password` | re-wrapped keys under a new salt and login key → 204 |
| `PUT /account/recovery` | `{current_login_key_hex, recovery_login_key_hex, wrapped_private_key_hex, wrapped_vault_key_hex}` → 204, replacing any phrase before, or 403 when the login key is wrong |

A session is `{token, expires_at, user}`; `user.id` is the vault id. Later requests send `Authorization: Bearer <token>`. Over the storage limit a blob `PUT` gets 507 `storage_limit_exceeded`; over the monthly traffic limit, 429 `traffic_limit_exceeded`.

## Blobs

Under `/vault/<id>/blob`: `PUT`, `GET` and `HEAD /<hash>`, `POST /exists`, `/read`, `/batch` (several at once) and `GET /config` (the server's pack size). A blob's name is the BLAKE3 hash of its bytes; readers must check it.

Blob bytes: `format (1) ‖ header ‖ sealed body`. The body's plaintext is `codec (1) ‖ payload`, with codec 0 stored as is and 1 zstd. Each chunk is sealed with XChaCha20-Poly1305 under a key derived from the vault and the BLAKE3 hash of its plaintext; the nonce is derived from the body and stored in the blob.

## Trees

A folder is a prolly tree of nodes in RFC 8949 core deterministic CBOR (shortest forms, definite lengths, sorted keys, no floats or tags), each encrypted and stored as a blob.

- **Node:** `[2, level, items]`. A leaf holds entries; an internal node holds `[last key, child hash, count]` per child.
- **Entry:** a map of numbered fields (name, hash, kind, size, count, item id, times, conflicts); every field, with an example and why it is there: [Stored formats](formats.md#directory-entry). Unknown fields must be kept when an entry is rewritten.
- **Order:** folders first, then names ignoring case, then the exact name; names are Unicode NFC.

## Commits

`POST /vault/<id>/commit {parents, root_hash, seq, seal}`; `GET /head`, `/heads`, `/history`, `/commits`; `POST /rollback`.

`seal = HMAC-SHA256(chain key, "truhe-commit-v2" ‖ 0x00 ‖ seq (u64 BE) ‖ H(prev) ‖ len(parents) (1 byte) ‖ parents ‖ H(root))`, where `H(x)` is `0x00` for none, else `0x01` and the 32 raw bytes. `seq` goes up by one per record and `prev` is the previous record's seal. A client verifies every head it reads and keeps the newest verified `(seq, seal)`; anything lower or different is treated as tampering.

When `/heads` returns more than one head, merge them before committing: three-way from the newest common ancestor, per path. A commit with two parents records the merge.

## Photo libraries

A library is the vault's `Photos` folder (others in `Photos/Libraries/<name>`):

| Path | Holds |
| --- | --- |
| `<root>/<file>` | Originals |
| `<root>/.photos.v1` | Index: one record per photo, keyed newest first (capture time, flags, location, thumbnail hash, stack, details) |
| `<root>/.thumbs/<item id>.thumb` | Thumbnail, JPEG, about 512 px |
| `<root>/.meta/<photo id>.xmp` | XMP sidecar |
| `<root>/.live/<photo id>.<ext>` | Live-photo clip |
| `<root>/Albums/<album>/` | Copies of the originals' entries |
| `<root>/.faces.v1`, `.people/` | Faces and people |
| `<root>/.dupes.v1` | Perceptual hashes for duplicates |

A photo, its thumbnail, sidecar and index record are committed together. The index records and their fields: [Stored formats](formats.md).

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
