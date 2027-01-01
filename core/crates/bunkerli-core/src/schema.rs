//! The record formats stored on the server, field by field, for `docs/formats.md`: each field's
//! number, type, an example value and why it is there. `tests/format_docs.rs` writes the page from
//! [`markdown`] and fails when the page is out of date or when a field constant in the code has no
//! description here (features.md "Stored format docs"). Numbers are the code's own constants, so
//! the page cannot name a field differently from what is written.

use crate::tree::dir_tree::CBOR_NODE_FORMAT;
use crate::tree::node::{conflict_field, entry_field};
use crate::tree::photo_index::{field, flag};

/// One stored format.
pub struct Format {
    pub title: &'static str,
    /// Where it is stored.
    pub stored: &'static str,
    pub about: &'static str,
    /// What the numbers in [`Format::fields`] are: a map's field numbers, an array's positions or
    /// a number's bits.
    pub numbering: Numbering,
    /// How a record of an index is keyed, for formats that are index records.
    pub key: Option<&'static str>,
    pub fields: &'static [Field],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Numbering {
    Field,
    Position,
    Bit,
}

/// One field of a format.
pub struct Field {
    pub number: u64,
    pub name: &'static str,
    /// Its CBOR type, and its unit or size.
    pub kind: &'static str,
    /// In CBOR diagnostic notation (RFC 8949, section 8).
    pub example: &'static str,
    /// Why it is needed.
    pub why: &'static str,
}

const fn f(number: u64, name: &'static str, kind: &'static str, example: &'static str, why: &'static str) -> Field {
    Field { number, name, kind, example, why }
}

const PHOTO_KEY: &str = "`<13 digits: 9999999999999 − capture time in Unix ms>/<item id of the original>`, so the tree's order is newest first and a page of the timeline is one range read. Example: `\"8239999999999/89b51b21eaf8b1bf508c7a954e5afaa3\"`.";

const TIMES: Field = f(
    field::TIMES,
    "times",
    "map: field number → uint (Unix ms)",
    "{1: 1760000000000, 3: 1760000123000}",
    "When each field was last set, so merging two devices' edits keeps the newer value of each field instead of the whole newer record.",
);

/// Every stored record format, in the order the page shows them.
pub static FORMATS: &[Format] = &[
    Format {
        title: "Tree node",
        stored: "A blob. Every folder, and every index such as `.photos.v1`, is a prolly tree of these nodes.",
        about: "A node of a tree, as a CBOR array. Leaves (level 0) hold the folder's entries or the index's records; the levels above hold pointers to the nodes below.",
        numbering: Numbering::Position,
        key: None,
        fields: &[
            f(0, "format", "uint", "2", "The node format. A reader refuses any other value, so an older client never misreads a newer layout."),
            f(1, "level", "uint", "0", "0 for a leaf; above that, how many levels of pointers lie below. Tells a reader whether the items are entries or pointers."),
            f(2, "items", "array", "[{0: \"IMG_0042.jpg\", 1: h'9f2c…', 2: 0, 3: 2481920}]", "In key order: a folder's directory entries, an index's `[key, record]` pairs, or pointers. Ordered so a lookup or a page of a listing reads only the nodes on its path."),
        ],
    },
    Format {
        title: "Pointer",
        stored: "An item of a tree node above level 0.",
        about: "One child of an internal node, as a CBOR array.",
        numbering: Numbering::Position,
        key: None,
        fields: &[
            f(0, "last key", "text", "\"8239999999999/89b51b21eaf8b1bf508c7a954e5afaa3\"", "The largest key under the child, so a lookup descends into one child without reading its neighbours."),
            f(1, "child", "bytes (32)", "h'3f9a…c2'", "The BLAKE3 hash naming the child node's blob."),
            f(2, "count", "uint", "412", "How many entries or records lie under the child, so counts and the nth item (the 1,000th photo) are found without reading every leaf."),
        ],
    },
    Format {
        title: "Directory entry",
        stored: "An item of a folder's leaf node.",
        about: "One file, folder or index in a folder. Fields a reader does not know are kept as they are when the entry is written again.",
        numbering: Numbering::Field,
        key: None,
        fields: &[
            f(entry_field::NAME, "name", "text (Unicode NFC)", "\"IMG_0042.jpg\"", "The name shown to the user. Stored in NFC so the same name typed on macOS (which hands out NFD) and elsewhere is one entry. The folder's order is worked out from it."),
            f(entry_field::HASH, "hash", "bytes (32)", "h'9f2c…41'", "The BLAKE3 hash of what the entry points at: the file's content, the folder's tree or the index's tree. It is what a reader fetches."),
            f(entry_field::KIND, "kind", "uint: 0 file, 1 folder, 2 index", "0", "How to read what `hash` names."),
            f(entry_field::SIZE, "size", "uint (bytes)", "2481920", "The file's size, so listings and storage use show it without fetching the content."),
            f(entry_field::COUNT, "count", "uint", "128", "How many entries the folder's tree holds, or records the index holds, so a folder's item count shows without reading it."),
            f(entry_field::ID, "id", "bytes (16), or text", "h'89b51b21eaf8b1bf508c7a954e5afaa3'", "The item's id, kept through renames and moves. Names are not unique, so a photo's record, thumbnail and sidecar find their original by id."),
            f(entry_field::MODIFIED, "modified", "uint (Unix ms)", "1760000000000", "When the content was last changed where it came from, kept through renames, moves and restores, so Finder and imports keep the file's own dates."),
            f(entry_field::CREATED, "created", "uint (Unix ms)", "1759990000000", "When the file was created where it came from. Same rules as `modified`."),
            f(entry_field::CONFLICTS, "conflicts", "array of conflict versions", "[{0: h'77ab…', 1: 2480011, 2: 1760000050000}]", "Versions another device made that lost to this one and are not resolved yet, so nobody's edit is dropped silently. Sorted by hash."),
        ],
    },
    Format {
        title: "Conflict version",
        stored: "An item of a directory entry's `conflicts`.",
        about: "A version of a file that two devices changed apart and that lost to the shown one.",
        numbering: Numbering::Field,
        key: None,
        fields: &[
            f(conflict_field::HASH, "hash", "bytes (32)", "h'77ab…'", "The losing version's content, so it can be opened or restored."),
            f(conflict_field::SIZE, "size", "uint (bytes)", "2480011", "Its size, shown when choosing between versions."),
            f(conflict_field::MODIFIED, "modified", "uint (Unix ms)", "1760000050000", "When it was changed, shown when choosing between versions."),
            f(conflict_field::CREATED, "created", "uint (Unix ms)", "1759990000000", "When it was created, kept so a restored version keeps its dates."),
        ],
    },
    Format {
        title: "Photo record",
        stored: "A record of a library's `.photos.v1` index.",
        about: "What the timeline needs about one photo without opening its original or sidecar. The record and its photo, thumbnail and sidecar are committed together. Numbers are never reused, and fields a reader does not know are kept.",
        numbering: Numbering::Field,
        key: Some(PHOTO_KEY),
        fields: &[
            f(field::FLAGS, "flags", "uint (bits, see Photo flags)", "21", "Yes-or-no facts about the photo in one small number."),
            f(field::THUMB, "thumb", "bytes (32)", "h'c0ef…7b'", "The thumbnail's content hash, so the grid fetches the 512 px thumbnail at once, without listing `.thumbs`."),
            f(field::LOCATION, "location", "array [uint or nint, uint or nint] (1e-4 degrees)", "[436532, -793832]", "Where it was taken, for the map and trips. In whole 1e-4 degrees (about 11 m) because canonical CBOR here has no floats."),
            f(4, "retired", "any", "\"89b5….thumb\"", "Retired: a thumbnail name from a layout before the index. Never written; kept untouched when a record still has it."),
            f(field::STACK, "stack", "text (opaque)", "\"7d1e2a90\"", "Photos sharing it are shown as one tile (a burst, RAW + JPEG)."),
            TIMES,
            f(field::CONFLICTS, "conflicts", "map: field number → array of [value or null, uint (Unix ms)]", "{3: [[[436500, -793800], 1760000000000]]}", "Values that lost to the shown one and are not resolved, for the fields a person sets (location, stack) and the sidecar's properties, so the person can choose."),
            f(field::DESCRIPTION, "description clash", "text (XML)", "\"<dc:description>…</dc:description>\"", "The losing `dc:description` of the sidecar, kept as XML. Only ever in `conflicts`: the sidecar holds the value."),
            f(field::RATING, "rating clash", "text (XML)", "\"<xmp:Rating>4</xmp:Rating>\"", "The losing `xmp:Rating`, as above."),
            f(field::TAGS, "tags clash", "text (XML)", "\"<dc:subject>…</dc:subject>\"", "The losing `dc:subject`, as above."),
            f(field::ROTATION, "rotation clash", "text (XML)", "\"<bunkerli:Rotation>90</bunkerli:Rotation>\"", "The losing `bunkerli:Rotation`, as above."),
        ],
    },
    Format {
        title: "Photo flags",
        stored: "The bits of a photo record's `flags`.",
        about: "A bit absent means no; the `…checked` bits tell \"looked and found nothing\" from \"not looked yet\".",
        numbering: Numbering::Bit,
        key: None,
        fields: &[
            f(flag::FAVOURITE, "favourite", "bit", "1", "Shown in Favorites."),
            f(flag::LIVE, "live", "bit", "2", "It has a live-photo clip in `.live/`, so the viewer plays it without looking."),
            f(flag::XMP, "sidecar", "bit", "4", "It has an XMP sidecar in `.meta/`, so a reader knows to fetch it for the description, rating and tags."),
            f(flag::WALL_CLOCK, "wall clock", "bit", "8", "The capture time is the local wall clock read as UTC, not an instant, so it is shown as taken whatever the viewer's time zone."),
            f(flag::GEO_CHECKED, "location checked", "bit", "16", "The location has been looked for, so a photo without one is not read again."),
            f(flag::STACK_CHECKED, "stack checked", "bit", "32", "The sidecar has been looked at for a stack, so it is not read again."),
            f(flag::STACK_PRIMARY, "stack cover", "bit", "64", "The photo its stack shows."),
            f(flag::ROTATE1, "rotation, low bit", "bit", "128", "With the next bit, quarter turns clockwise the photo is shown rotated (0 to 3), so a rotation needs no new original."),
            f(flag::ROTATE2, "rotation, high bit", "bit", "256", "The high bit of the quarter turns: 256 is a half turn."),
            f(flag::HDR, "HDR", "bit", "512", "The original has a gain map or an HDR transfer curve, so it is shown in HDR. Meaningful only with `HDR checked`."),
            f(flag::HDR_CHECKED, "HDR checked", "bit", "1024", "The original has been looked at for HDR, so it is not read again."),
        ],
    },
    Format {
        title: "Duplicates record",
        stored: "A record of a library's `.dupes.v1` index.",
        about: "What finding duplicates needs about a photo, worked out once by one device and shared with the others.",
        numbering: Numbering::Field,
        key: Some("As a photo record's."),
        fields: &[
            f(field::PHASH, "perceptual hash", "uint (64 bits)", "18364758544493064720", "The thumbnail's perceptual hash: photos whose hashes are close are offered as duplicates, without comparing images."),
            f(field::WIDTH, "width", "uint (pixels)", "4032", "The original's width: of two duplicates otherwise alike, the larger is kept."),
            f(field::HEIGHT, "height", "uint (pixels)", "3024", "The original's height, as above."),
            f(field::APART, "kept apart", "text (opaque)", "\"c41f09d2\"", "Photos a person said are not duplicates share it, so they are never offered again."),
            f(field::FORMAT, "format", "text", "\"heic\"", "How the original is stored, read from its start: `raw`, `heic`, `avif`, `jpeg`, `png`, `webp`, `gif`, `tiff` or `other`. A camera format is kept over a conversion of the same shot."),
            f(field::JPEG_QUALITY, "JPEG quality", "uint (1 to 100)", "92", "The quality a JPEG's quantisation tables correspond to: of two copies, the less compressed is kept."),
            f(field::CAMERA, "camera metadata", "uint (0 or 1)", "1", "1 when its EXIF names the camera (make or model): a copy that lost it was re-encoded."),
            f(field::SOFTWARE, "software", "text", "\"Adobe Photoshop 25.0\"", "The EXIF software tag as written: a messaging app or editor there marks a re-encode."),
            f(field::HEADER, "header read", "uint", "1", "Which reading of the original's start filled the fields above; a record without it, or with an older one, is read again."),
        ],
    },
    Format {
        title: "Search record",
        stored: "A record of a library's `.search.v1` index. The model is part of the name, so another model is another index.",
        about: "A photo's semantic vector for search by description, made once by one device and shared.",
        numbering: Numbering::Field,
        key: Some("As a photo record's."),
        fields: &[
            f(field::THUMB, "thumb", "bytes (32)", "h'c0ef…7b'", "The thumbnail the vector was made from, so a photo whose thumbnail changed (a rotation) is embedded again."),
            f(field::VECTOR, "vector", "bytes (at most 4,096)", "h'0002…'", "The vector, as the app encodes it."),
        ],
    },
    Format {
        title: "Faces record",
        stored: "A record of a library's `.faces.v1` index.",
        about: "The faces found in a photo and who each was matched to, worked out once and shared.",
        numbering: Numbering::Field,
        key: Some("As a photo record's."),
        fields: &[
            f(field::FACES, "faces", "bytes (at most 256 KiB)", "h'7b22…7d'", "The photo's face file as the app encodes it: every face found, its box and embedding, and its person."),
        ],
    },
    Format {
        title: "Person record",
        stored: "A record of a library's `.people.v1` index.",
        about: "One person. Each field is set on its own with its time, so two devices changing different things about one person never undo each other.",
        numbering: Numbering::Field,
        key: Some("The person's id. Example: `\"5c0d2e7f4a9b4c1d8e3f6a7b9c0d1e2f\"`."),
        fields: &[
            f(field::PERSON_NAME, "name", "text", "\"Alex\"", "The name a person gave them, for People and search."),
            f(field::PERSON_VISIBILITY, "visibility", "uint: 1 hidden, 2 shown", "2", "Whether they were hidden or shown on purpose; absent, the number of photos they appear in decides."),
            f(field::PERSON_INTO, "merged into", "text", "\"9a8b7c6d5e4f40312a1b0c9d8e7f6a5b\"", "The person this one was merged into, so faces matched to either show as one person."),
            f(field::PERSON_COVER, "cover", "bytes (at most 64 KiB)", "h'7b22…7d'", "The cover a person chose, as the app encodes it."),
            f(field::PERSON_MODEL, "model", "text", "\"face_recognition_sface_2021dec\"", "The embedder their faces came from, so faces from another model are not matched against them."),
            f(field::PERSON_CLUSTER, "cluster", "bytes (at most 64 KiB)", "h'7b22…7d'", "What matching keeps (centroid, face count, best face) as the app encodes it, so a new face is matched without reading every face of theirs."),
            TIMES,
        ],
    },
];

/// docs/formats.md.
pub fn markdown() -> String {
    let mut out = String::from(
        "<!-- Generated from core/crates/bunkerli-core/src/schema.rs by scripts/generate-format-docs.sh; do not edit. -->\n\n# Stored formats\n\n",
    );
    out.push_str(&format!(
        "The records the apps are meant to store on the server, field by field, as designed. Bunkerli is experimental and unreviewed, and this page is not a guarantee ([Status and disclaimer](disclaimer.md)). Everything is canonical CBOR (RFC 8949 core deterministic encoding: shortest forms, definite lengths, sorted keys, no floats or tags), encrypted into blobs as [Protocol and formats](protocol.md) describes. Records are maps of numbered fields: a number is never reused, and a field a reader does not know is kept as it is when the record is written again. Examples are in CBOR diagnostic notation; `…` shortens a long byte string. Tree nodes start with format {CBOR_NODE_FORMAT}.\n\n",
    ));
    out.push_str("| Format | Stored |\n| --- | --- |\n");
    for format in FORMATS {
        out.push_str(&format!("| [{}](#{}) | {} |\n", format.title, anchor(format.title), cell(format.stored)));
    }
    for format in FORMATS {
        out.push_str(&format!("\n## {}\n\n{}\n\n**Stored:** {}\n\n", format.title, format.about, format.stored));
        if let Some(key) = format.key {
            out.push_str(&format!("**Key:** {key}\n\n"));
        }
        let number = match format.numbering {
            Numbering::Field => "Field",
            Numbering::Position => "Position",
            Numbering::Bit => "Bit",
        };
        out.push_str(&format!("| {number} | Name | Type | Example | Why |\n| ---: | --- | --- | --- | --- |\n"));
        for field in format.fields {
            out.push_str(&format!("| {} | {} | {} | `{}` | {} |\n", field.number, field.name, cell(field.kind), field.example.replace('|', "\\|"), cell(field.why)));
        }
    }
    out
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

fn anchor(title: &str) -> String {
    title.to_lowercase().replace(' ', "-")
}
