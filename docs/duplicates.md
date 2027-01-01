# Choosing which duplicate to keep

When Bunkerli Photos finds copies of the same photo, it marks one as the one to keep. Merging moves the other copies' albums and metadata onto it, then deletes the other copies. This page explains how that photo is chosen.

## There is no standard quality score

No single "photo quality score" is shared across tools.

- **Research measures** give one number per image, but each comes from its own model and they can disagree with each other:
    - no-reference image quality measures such as BRISQUE, NIQE and PIQE;
    - learned models such as NIMA and MUSIQ.
- **Platform scores**, like the aesthetics score Apple's Vision framework gives, rate how good a picture looks, not which file is the least damaged copy.
- **Size rules**, such as keeping the largest file or the most pixels, can pick an upscale, or a re-encode saved at a higher bitrate, over the original.

Bunkerli does not compute one score either. It compares the copies fact by fact in a fixed order, and the first fact that tells two copies apart decides. A fact lower in the list only matters when every fact above it is equal. Each group shows that deciding fact as its reason, for example "Kept: less compressed".

The idea is that **the least processed copy wins**: the file closest to what the camera wrote. It is a guess from a few facts and can be wrong, so look before you delete anything.

## The order

| # | Fact | Better | Reason shown |
| --- | --- | --- | --- |
| 1 | Format | RAW, then HEIC or AVIF, then everything else | `camera_format` |
| 2 | Camera metadata | EXIF has a camera make or model | `camera_metadata` |
| 3 | Software tag | Names no messaging app and no editor | `not_from_messaging_app` / `not_edited` |
| 4 | Compression | Lossless (RAW, PNG, TIFF), then the higher JPEG quality | `less_compressed` |
| 5 | Blockiness (measured) | Lower | `less_blocky` |
| 6 | Detail (measured) | Higher | `more_detail` |
| 7 | Pixels | More | `more_pixels` |
| 8 | File size | Larger | `larger_file` |
| 9 | Capture time | Older | `older` |
| 10 | File name | Alphabetical, so the order is always the same | `alike` |

If nothing up to the capture time tells the two best copies apart, the reason is `alike`.

### 1–3: Is it a known re-encode?

These facts come from the first megabyte of the file, which the duplicate scan reads anyway. One device reads them and stores them with the photo's duplicates record (see [Stored formats](formats.md#duplicates-record)), so every device ranks the same way. Photos scanned before these facts existed have that first megabyte read once, and the pass resumes where it left off.

- **Format** is read from the file's signature, not its name:
    - JPEG, PNG, GIF and WebP by their magic bytes;
    - HEIC and AVIF by their `ftyp` brands;
    - RAW by the Canon (CR2, CR3), Fujifilm, Olympus, Panasonic and Sigma signatures, or a TIFF that carries a DNG version or a camera make or model and no editor tag.
- **Camera metadata:** the EXIF `Make` or `Model` tag is present. Messaging apps and many export paths strip EXIF. A copy without it is very likely not the original.
- **Software tag:** the EXIF `Software` tag is stored as written, at most 100 characters. It is classified only when ranking, so the lists can grow without rewriting stored data. The tag is lowercased and matched by substring.
    - **Messaging apps:** WhatsApp, Telegram, Signal, Messenger, Facebook, Instagram, Snapchat, WeChat, Viber, KakaoTalk, Discord, Skype, Threema.
    - **Editors and upscalers:** Adobe, Photoshop, Lightroom, GIMP, Snapseed, VSCO, Picasa, Paint.NET, Pixelmator, Affinity, Luminar, Capture One, darktable, RawTherapee, ACDSee, PhotoScape, Fotor, PicsArt, Facetune, Meitu, Canva, Topaz, Gigapixel, Upscayl, waifu2x, Remini, IrfanView, XnView, ImageMagick, Windows Photo.
    - A camera's firmware version or a phone's system version is in neither list, so it doesn't count against the photo.
    - The names are there only to recognise the tag. They are no comment on those products.

Camera metadata ranks above the software tag. Otherwise a messaging copy with its EXIF stripped would beat an editor export that kept the camera's details.

### 4: Compression

For a JPEG, the quality setting is worked out from the file's luminance quantisation table:

1. Each table entry `t` above 1 and below 255 is compared with the standard libjpeg luminance table: `scale = (100·t − 50) / standard`.
2. The average scale is turned back into a quality: `(200 − scale) / 2` when the scale is 100 or less, otherwise `5000 / scale`.
3. The result is rounded and clamped to 1–100.

This aims to give the libjpeg setting for files libjpeg wrote, and an estimate for other encoders. Lossless formats count as 101, so they rank above any JPEG. An unknown quality counts as 0.

### 5–6: Pixel measures

These need each copy's full image, so they are worked out only when someone opens a group's review on their device. They are never computed during the background scan. They count only when every copy in the group was measured together. Otherwise rules 5 and 6 are skipped and rule 7 decides.

All measures use brightness only: `Y = (299·R + 587·G + 114·B) / 1000`.

- **Blockiness** looks for the 8×8 grid that JPEG coding leaves behind.
    - It is measured on each copy at its own size, so the grid lines up with its blocks.
    - The average step in brightness between neighbouring pixels across a block border (columns and rows 7→8, 15→16, …) is divided by the average step inside blocks.
    - 1.0 means no visible grid, and higher means blockier.
- **Detail** is the variance of the Laplacian (`4·c − up − down − left − right`).
    - It is measured after every copy is scaled down, with a triangle filter, to the smallest copy's width and height.
    - So an upscale shows only the detail it really has. Its extra pixels add nothing, and the original wins on detail, where it would lose on pixel count.

Measures are compared in bands, so tiny differences decide nothing. Blockiness is rounded to tenths. Detail is compared on its logarithm, so copies within about 10% of each other count as equal.

Raw noise is not ranked on its own. A lossy re-encode smooths out sensor grain, so "least noise" would choose the worse copy. Noise matters only as added artifacts, which blockiness measures.

### 7–10: Tiebreaks

Pixels and file size only break ties between copies that are equal on everything above. Then the older capture time wins, then the file name, so the order never depends on how the photos were listed.

## Examples

| Copies | Kept | Reason |
| --- | --- | --- |
| iPhone HEIC and a JPEG converted from it | HEIC | `camera_format` |
| Original JPEG, and a larger JPEG received through WhatsApp with no EXIF | Original | `camera_metadata` |
| Original at quality 92, and the same shot re-saved at quality 75 | Quality 92 | `less_compressed` |
| Original at 1000×750, and a 3× AI upscale with the same header facts | Upscale before the review; original after it | `more_pixels`, then `more_detail` |
| Two byte-identical files | The older, then by name | `older` / `alike` |

## Where it lives

- Ranking: `core/crates/bunkerli-photos/src/duplicates.rs` (`rank`, `KeeperReason`)
- Header facts: `core/crates/bunkerli-photos/src/file_header.rs`
- Pixel measures and JPEG quality: `core/crates/bunkerli-photos/src/image_compare.rs` (`measure_pixels`, `quality`, `jpeg_quality_of`)
- Tests: `cargo test -p bunkerli-photos --lib -- duplicates:: file_header::`

---

Bunkerli is provided as is, without warranty. This page describes the intended design, which the code may not match everywhere. See [Status and disclaimer](disclaimer.md).
