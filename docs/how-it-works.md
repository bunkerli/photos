# How it is meant to work

On the device: a photo is chunked and compressed, each chunk is encrypted, the encrypted chunks are listed in a tree of encrypted nodes, and a sealed commit points at the tree.

On the server: encrypted chunks and tree nodes go to the blob store, and commits go to the commit log.

## Vault

Each account has one vault: a tree of folders and files, like a file system. Bunkerli Photos keeps its libraries under the vault's `Photos` folder. A library is a folder of originals plus hidden entries for thumbnails, sidecars, live-photo clips and indexes.

## Chunks and blobs

A file is split by content-defined chunking, keyed per vault so that chunk boundaries are hard to predict. Each chunk is compressed when that helps, then encrypted with a key derived from its own content. Identical chunks therefore encrypt identically and are stored once. A blob is named by the BLAKE3 hash of its ciphertext, so the server can check it without reading it.

## Trees

Folders are prolly trees: nodes encoded as deterministic CBOR, encrypted and stored as blobs. A change rewrites only the nodes on its path, so a new version costs a few small blobs and two versions can be compared quickly. Per-photo details (capture time, favourite, location, thumbnail) live in an index tree, `.photos.v1`, built the same way.

## Commits

A commit points at a root node. Commits are sealed with a keyed hash chain: each record carries a sequence number and an HMAC over the previous seal. Devices are meant to verify every head they read and remember the newest, and to refuse a log that is cut back, reordered or edited after that.

## Sync

Changes are recorded on the device as small, idempotent operations and show immediately from a local head. They are pushed as commits on the newest server head. When two devices commit at once the log forks; the next device to commit merges the two heads three ways from their last common ancestor. Photo details merge field by field; for a file changed on both sides, both versions should be kept until you choose one.

## On-device features

Place names (GeoNames) and duplicate detection run in the app, as do face recognition (SFace) and search by description (TinyCLIP) in builds that include them. Their results are stored in the vault as encrypted indexes, so every device shares them.

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
