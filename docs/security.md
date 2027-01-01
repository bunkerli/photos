# Security design

> **Not reviewed.** This page describes what the design is **intended** to achieve. Nobody qualified has reviewed the design or the code, so assume there are mistakes, some of which could expose your data. Nothing here is a guarantee. See [Status and disclaimer](disclaimer.md).

## What the server is designed to see

- Your username and, like any server, your devices' network addresses.
- The time and size of each upload, which devices are signed in, and how much you store and transfer.
- Encrypted blobs, named by the hash of their ciphertext, and their sizes.
- The commit log: times, sequence numbers, root hashes and seals.
- Mirrors, share links and background jobs: that they exist, when they run and which blobs a link covers.

[Server records](server-records.md) lists the stored fields.

The design doesn't need the server to have your password, keys, file names, folder structure, photo contents, dates, places, faces or search data, and the apps are meant never to send them unencrypted.

## Keys

- Your password is stretched on the device with Argon2id (64 MiB, 3 passes) into a master key.
- HKDF splits it into a **login key**, sent to the server to prove your password, and a **key-encrypting key** that stays on the device.
- The key-encrypting key wraps the vault key and an X25519 key pair; the server stores them only wrapped. Changing your password re-wraps these keys and re-encrypts nothing, so it doesn't lock out someone who already has the vault key.
- An optional **recovery phrase** is 12 words from the BIP39 English list: 128 random bits and a 4-bit checksum, so most mistyped words are caught on the device (phrases made before 2026-12-22 have 24 words, 256 bits, and still work). Being random, it is not stretched: HKDF-SHA256 over its bytes gives a **recovery login key** (`truhe/account/recovery-login-key/v1`), which the server hashes and checks like a login key, and a **recovery key** (`truhe/account/recovery-key/v1`), which wraps the vault key and the X25519 private key a second time. The server is sent those two wrapped keys and the recovery login key, of which it stores a hash, not the phrase or the recovery key. Making a phrase needs the password; making another replaces it.
- Recovering sends the recovery login key, gets back the recovery-wrapped keys, unwraps them on the device, wraps them under a new password and replaces the login key; other sessions end. The recovery wrapping is untouched, so the phrase keeps working.
- Each mirror keeps the account's salt and wrapped keys, those of the recovery phrase included, so the password or the phrase opens a mirror without the server (the apps offer this with the phrase, on the sign-in screen). The mirror's store never gets a login key, but it keeps every set of wrapped keys it was given: an old password or a replaced phrase still opens the mirror's copy.
- Each chunk is encrypted with XChaCha20-Poly1305 under a key derived from the vault and the chunk's own content, with a deterministic nonce. Identical chunks in a vault give identical blobs, which is how they are stored once.

## Integrity

- Blobs are checked against their hash when read, which is meant to stop a server swapping one for another.
- Commits are sealed with an HMAC chain keyed from the vault key. The server doesn't have that key, so it shouldn't be able to forge a seal, and devices are meant to refuse a log that is older than, or different from, what they have already seen.

## Known limits of the design

This list is not complete.

- Nothing here has been independently reviewed.
- The server can delete or withhold data, or refuse to answer.
- A device that hasn't seen a newer version can't know that the server is hiding it, so a new device can be shown an old state.
- Chunk and blob sizes are visible; small files are not padded. When and how much you upload is visible too.
- Identical content in one vault is visible as one blob.
- The apps have to handle your data unencrypted. Databases, thumbnails, downloaded files and remembered keys on a device rely on that device's own protection.
- Signing out is meant to delete the vault's data from that device. It is ordinary file deletion, not secure erasure, so traces can remain on the disk or in device backups. App settings, logs and saved sign-ins for import services (such as Immich) are kept.
- The Hidden library is a lock on the app's screen, not separate encryption. Anyone who has your password or can read the app's data can get at those photos. A device with no screen lock opens Hidden without asking.
- A compromised device, operating system, app build or dependency defeats all of it.
- A weak password can be guessed by whoever runs or copies the server.
- Losing your password without a recovery phrase means losing your data. Anyone with the password or recovery phrase can open the vault.
- The map asks a third party for map images (Apple Maps, or OpenStreetMap in the Flutter app), which can tell the area you are viewing.
