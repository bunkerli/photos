//! Turns Immich's full record of an asset (`GET /assets/{id}`) into a sidecar (`immich_sidecar.dart`):
//! every field with a standard XMP home goes there, the rest goes in the `bunkerli:` properties, and
//! the whole record is kept verbatim.

use chrono::DateTime;
use serde_json::Value;

use crate::capture_time::ResolvedCaptureTime;
use crate::xmp::{SidecarData, XmpPerson};

fn double(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn string(v: &Value) -> Option<String> {
    let text = match v {
        Value::Null => return None,
        Value::String(s) => s.trim().to_string(),
        other => other.to_string().trim().to_string(),
    };
    (!text.is_empty()).then_some(text)
}

fn date(v: &Value) -> Option<i64> {
    DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|t| t.timestamp_millis())
}

/// Immich sends a video's length as `H:MM:SS.ffffff`.
pub fn duration_seconds(raw: &Value) -> Option<f64> {
    if let Some(n) = raw.as_f64() {
        return Some(n);
    }
    let text = raw.as_str()?.trim();
    let mut parts = text.split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || h.is_empty() || !h.bytes().all(|b| b.is_ascii_digit()) || m.len() != 2 || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (whole, _) = s.split_once('.').unwrap_or((s, ""));
    if whole.len() != 2 || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds = h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?;
    (seconds > 0.0).then_some(seconds)
}

fn people(detail: &Value) -> Vec<XmpPerson> {
    let mut out = Vec::new();
    let mut face = |face: &Value, name: Option<String>, person_id: Option<String>| {
        let (w, h) = (double(&face["imageWidth"]), double(&face["imageHeight"]));
        let (Some(w), Some(h)) = (w, h) else { return };
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (Some(x1), Some(y1), Some(x2), Some(y2)) = (double(&face["boundingBoxX1"]), double(&face["boundingBoxY1"]), double(&face["boundingBoxX2"]), double(&face["boundingBoxY2"])) else { return };
        out.push(XmpPerson {
            name,
            person_id,
            center_x: ((x1 + x2) / 2.0 / w).clamp(0.0, 1.0),
            center_y: ((y1 + y2) / 2.0 / h).clamp(0.0, 1.0),
            width: ((x2 - x1).abs() / w).clamp(0.0, 1.0),
            height: ((y2 - y1).abs() / h).clamp(0.0, 1.0),
        });
    };
    for person in detail["people"].as_array().into_iter().flatten().filter(|p| p.is_object()) {
        for f in person["faces"].as_array().into_iter().flatten().filter(|f| f.is_object()) {
            face(f, string(&person["name"]), string(&person["id"]));
        }
    }
    for f in detail["unassignedFaces"].as_array().into_iter().flatten().filter(|f| f.is_object()) {
        face(f, None, None);
    }
    out
}

/// What goes into the sidecar besides Immich's record.
pub struct SidecarInputs<'a> {
    pub resolved: &'a ResolvedCaptureTime,
    pub imported_at_ms: i64,
    pub visibility: &'a str,
    pub favorite: bool,
    pub duration_seconds_from_file: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

pub fn sidecar_from_immich(detail: &Value, i: &SidecarInputs) -> SidecarData {
    let empty = Value::Null;
    let exif = if detail["exifInfo"].is_object() { &detail["exifInfo"] } else { &empty };
    let face_size = detail["people"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|p| p["faces"].as_array().into_iter().flatten())
        .chain(detail["unassignedFaces"].as_array().into_iter().flatten())
        .find(|f| f.is_object() && int(&f["imageWidth"]).is_some())
        .map(|f| (int(&f["imageWidth"]), int(&f["imageHeight"])))
        .unwrap_or((None, None));
    let stack = detail["stack"].is_object().then(|| &detail["stack"]);
    let immich_rating = int(&exif["rating"]);
    // A favorite always reads back as a 5-star rating (the common XMP field every other tool
    // already understands), on top of whatever Immich's own rating says: the two aren't the same
    // axis in Immich, but there's no separate standard field for a plain favorite flag.
    let rating = if i.favorite { Some(5) } else { immich_rating.filter(|r| (0..=5).contains(r)) };
    SidecarData {
        description: string(&exif["description"]),
        rating,
        tags: detail["tags"].as_array().into_iter().flatten().filter(|t| t.is_object()).filter_map(|t| string(&t["value"]).or_else(|| string(&t["name"]))).collect(),
        wall_ms: Some(i.resolved.wall_ms),
        offset_minutes: i.resolved.offset_minutes,
        modified_utc_ms: date(&detail["fileModifiedAt"]),
        latitude: i.latitude.or_else(|| double(&exif["latitude"])),
        longitude: i.longitude.or_else(|| double(&exif["longitude"])),
        city: string(&exif["city"]),
        state: string(&exif["state"]),
        country: string(&exif["country"]),
        make: string(&exif["make"]),
        model: string(&exif["model"]),
        lens: string(&exif["lensModel"]),
        f_number: double(&exif["fNumber"]),
        focal_length: double(&exif["focalLength"]),
        exposure_time: string(&exif["exposureTime"]),
        iso: int(&exif["iso"]),
        orientation: int(&exif["orientation"]),
        people: people(detail),
        regions_width: face_size.0,
        regions_height: face_size.1,
        source: "immich".into(),
        date_source: Some(i.resolved.source.label().into()),
        imported_at_utc_ms: Some(i.imported_at_ms),
        created_at_utc_ms: date(&detail["fileCreatedAt"]),
        original_file_name: string(&detail["originalFileName"]),
        original_path: string(&detail["originalPath"]),
        immich_id: string(&detail["id"]),
        checksum: string(&detail["checksum"]),
        device_asset_id: string(&detail["deviceAssetId"]),
        device_id: string(&detail["deviceId"]),
        visibility: Some(i.visibility.into()),
        archived: Some(i.visibility == "archive" || detail["isArchived"] == Value::Bool(true)),
        stack_id: stack.and_then(|s| string(&s["id"])),
        stack_primary: stack.map(|s| s["primaryAssetId"] == detail["id"]),
        stack_count: stack.and_then(|s| int(&s["assetCount"])),
        duration_seconds: i.duration_seconds_from_file.or_else(|| duration_seconds(&detail["duration"])),
        raw_json: Some(detail.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture_time::DateSource;
    use serde_json::json;

    #[test]
    fn durations_read_immich_clock_form() {
        assert_eq!(duration_seconds(&json!("0:01:30.500000")), Some(90.5));
        assert_eq!(duration_seconds(&json!("1:00:00.000000")), Some(3600.0));
        assert_eq!(duration_seconds(&json!("0:00:00.000000")), None);
        assert_eq!(duration_seconds(&json!("soon")), None);
        assert_eq!(duration_seconds(&json!(12.5)), Some(12.5));
    }

    #[test]
    fn the_record_becomes_a_sidecar() {
        let detail = json!({
            "id": "a1", "checksum": "c", "originalFileName": "IMG_1.jpg", "fileCreatedAt": "2024-05-06T07:08:09.000Z", "isArchived": false,
            "exifInfo": {"description": " Beach ", "rating": 3, "latitude": 48.85, "longitude": 2.35, "city": "Paris", "iso": 100, "fNumber": 1.8},
            "tags": [{"value": "trips/2024"}, {"name": "sea"}, {"foo": 1}],
            "people": [{"id": "p1", "name": "Ann", "faces": [{"imageWidth": 1000, "imageHeight": 500, "boundingBoxX1": 100, "boundingBoxY1": 50, "boundingBoxX2": 300, "boundingBoxY2": 250}]}],
            "unassignedFaces": [{"imageWidth": 1000, "imageHeight": 500, "boundingBoxX1": 0, "boundingBoxY1": 0, "boundingBoxX2": 100, "boundingBoxY2": 100}],
            "stack": {"id": "s1", "primaryAssetId": "a1", "assetCount": 3}
        });
        let resolved = ResolvedCaptureTime { wall_ms: 1_000, source: DateSource::FileMetadata, offset_minutes: Some(120) };
        let data = sidecar_from_immich(&detail, &SidecarInputs { resolved: &resolved, imported_at_ms: 5, visibility: "timeline", favorite: false, duration_seconds_from_file: None, latitude: None, longitude: None });
        assert_eq!((data.description.as_deref(), data.rating, data.city.as_deref(), data.iso), (Some("Beach"), Some(3), Some("Paris"), Some(100)));
        assert_eq!(data.tags, ["trips/2024", "sea"]);
        assert_eq!((data.people.len(), data.people[0].name.as_deref()), (2, Some("Ann")));
        assert!((data.people[0].center_x - 0.2).abs() < 1e-9 && (data.people[0].width - 0.2).abs() < 1e-9 && (data.people[0].height - 0.4).abs() < 1e-9);
        assert_eq!((data.stack_id.as_deref(), data.stack_primary, data.stack_count, data.regions_width), (Some("s1"), Some(true), Some(3), Some(1000)));
        assert_eq!((data.latitude, data.archived, data.source.as_str()), (Some(48.85), Some(false), "immich"));
        let favorite = sidecar_from_immich(&detail, &SidecarInputs { resolved: &resolved, imported_at_ms: 5, visibility: "archive", favorite: true, duration_seconds_from_file: Some(4.0), latitude: Some(1.0), longitude: Some(2.0) });
        assert_eq!((favorite.rating, favorite.archived, favorite.duration_seconds, favorite.latitude), (Some(5), Some(true), Some(4.0), Some(1.0)));
    }
}
