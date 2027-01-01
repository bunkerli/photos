//! A photo's XMP sidecar (`metadata/xmp_sidecar.dart`): writing it, reading back what the viewer
//! shows, and rewriting single properties of a document already written, leaving the rest of it
//! as it was.

use chrono::{Datelike, Timelike};
use bunkerli_core::xml::{Document, Element, Node};

pub const BUNKERLI_NAMESPACE: &str = "https://github.com/bunkerli/photos/ns/1.0/";

/// Google Camera's namespace. Its burst properties (`GCamera:BurstID`, the burst every shot of it
/// shares, and `GCamera:BurstPrimary`, 1 on the shot shown for it) are the one widely read
/// convention for "these photos go together, show this one", so stacks are written with them.
pub const GOOGLE_CAMERA_NAMESPACE: &str = "http://ns.google.com/photos/1.0/camera/";

/// A face (or other person region) in a photo: where it is and, if known, whose it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XmpPerson {
    pub name: Option<String>,
    pub person_id: Option<String>,
    /// The centre and size of the region as fractions of the image, per the MWG regions spec.
    pub center_x: f64,
    pub center_y: f64,
    pub width: f64,
    pub height: f64,
}

/// Everything the sidecar of one photo can say.
#[derive(Clone, Debug, PartialEq)]
pub struct SidecarData {
    pub description: Option<String>,
    pub rating: Option<i64>,
    pub tags: Vec<String>,
    /// The capture time as a local wall clock (UTC-labelled ms), with its UTC offset in minutes.
    pub wall_ms: Option<i64>,
    pub offset_minutes: Option<i64>,
    pub modified_utc_ms: Option<i64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub f_number: Option<f64>,
    pub focal_length: Option<f64>,
    pub exposure_time: Option<String>,
    pub iso: Option<i64>,
    pub orientation: Option<i64>,
    pub people: Vec<XmpPerson>,
    pub regions_width: Option<i64>,
    pub regions_height: Option<i64>,
    pub source: String,
    pub date_source: Option<String>,
    pub imported_at_utc_ms: Option<i64>,
    pub created_at_utc_ms: Option<i64>,
    pub original_file_name: Option<String>,
    pub original_path: Option<String>,
    pub immich_id: Option<String>,
    pub checksum: Option<String>,
    pub device_asset_id: Option<String>,
    pub device_id: Option<String>,
    pub visibility: Option<String>,
    pub archived: Option<bool>,
    pub stack_id: Option<String>,
    pub stack_primary: Option<bool>,
    pub stack_count: Option<i64>,
    pub duration_seconds: Option<f64>,
    /// The complete source record, verbatim, so nothing is lost even if a field has no home above.
    pub raw_json: Option<String>,
}

impl Default for SidecarData {
    fn default() -> Self {
        SidecarData {
            description: None, rating: None, tags: Vec::new(), wall_ms: None, offset_minutes: None, modified_utc_ms: None, latitude: None,
            longitude: None, city: None, state: None, country: None, make: None, model: None, lens: None, f_number: None, focal_length: None,
            exposure_time: None, iso: None, orientation: None, people: Vec::new(), regions_width: None, regions_height: None,
            source: "import".into(), date_source: None, imported_at_utc_ms: None, created_at_utc_ms: None, original_file_name: None,
            original_path: None, immich_id: None, checksum: None, device_asset_id: None, device_id: None, visibility: None, archived: None,
            stack_id: None, stack_primary: None, stack_count: None, duration_seconds: None, raw_json: None,
        }
    }
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(*c, '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn dt(ms: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().naive_utc()
}

/// An XMP date: the wall clock, with `Z` or `+hh:mm` when the offset is known.
pub fn xmp_date(wall_ms: i64, offset_minutes: Option<i64>) -> String {
    let w = dt(wall_ms);
    let base = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", w.year(), w.month(), w.day(), w.hour(), w.minute(), w.second());
    match offset_minutes {
        None => base,
        Some(0) => format!("{base}Z"),
        Some(o) => {
            let m = o.abs();
            format!("{base}{}{:02}:{:02}", if o < 0 { '-' } else { '+' }, m / 60, m % 60)
        }
    }
}

fn instant(utc_ms: i64) -> String {
    xmp_date(utc_ms, Some(0))
}

/// XMP's GPS coordinate text: `degrees,minutes.fractionH` (`52,30.5000N`).
pub fn xmp_coordinate(value: f64, latitude: bool) -> String {
    let abs = value.abs();
    let degrees = abs.floor();
    let minutes = (abs - degrees) * 60.0;
    let hemisphere = if latitude { if value < 0.0 { 'S' } else { 'N' } } else if value < 0.0 { 'W' } else { 'E' };
    format!("{},{:.4}{}", degrees as i64, minutes, hemisphere)
}

/// A coordinate in XMP's notation (`52,30.5000N`, `13,15.0000W`) as signed degrees.
pub fn parse_xmp_coordinate(text: Option<&str>) -> Option<f64> {
    let t = text?.trim();
    let hemisphere = t.chars().last().filter(|c| "NSEW".contains(*c))?;
    let body = &t[..t.len() - 1];
    let (deg, min) = body.split_once(',')?;
    if deg.is_empty() || !deg.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let well_formed = !min.is_empty() && min.split('.').count() <= 2 && min.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !well_formed {
        return None;
    }
    let degrees = deg.parse::<i64>().ok()? as f64 + min.parse::<f64>().ok()? / 60.0;
    Some(if "SW".contains(hemisphere) { -degrees } else { degrees })
}

fn rational(value: f64) -> String {
    format!("{}/100", (value * 100.0).round() as i64)
}

fn number(v: f64) -> String {
    let text = format!("{v:.6}");
    let trimmed = text.trim_end_matches('0');
    trimmed.strip_suffix('.').unwrap_or(trimmed).to_string()
}

/// The sidecar as an XMP packet: standard properties where XMP has them, `bunkerli:` for the rest.
pub fn build_xmp(d: &SidecarData) -> String {
    let mut out = String::new();
    let mut line = |text: String| {
        out.push_str("    ");
        out.push_str(&text);
        out.push('\n');
    };
    fn prop(line: &mut impl FnMut(String), name: &str, value: Option<String>) {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            line(format!("<{name}>{}</{name}>", escape(&v)));
        }
    }
    fn bag(line: &mut impl FnMut(String), name: &str, values: &[String], container: &str) {
        if values.is_empty() {
            return;
        }
        line(format!("<{name}>"));
        line(format!("  <rdf:{container}>"));
        for v in values {
            line(format!("    <rdf:li>{}</rdf:li>", escape(v)));
        }
        line(format!("  </rdf:{container}>"));
        line(format!("</{name}>"));
    }

    if let Some(desc) = d.description.as_ref().filter(|s| !s.trim().is_empty()) {
        line("<dc:description>".into());
        line("  <rdf:Alt>".into());
        line(format!("    <rdf:li xml:lang=\"x-default\">{}</rdf:li>", escape(desc)));
        line("  </rdf:Alt>".into());
        line("</dc:description>".into());
    }
    let mut subjects: Vec<String> = Vec::new();
    for t in &d.tags {
        let last = t.rsplit('/').next().unwrap_or(t).to_string();
        if !subjects.contains(&last) {
            subjects.push(last);
        }
    }
    bag(&mut line, "dc:subject", &subjects, "Bag");
    let mut hierarchical: Vec<String> = Vec::new();
    for t in &d.tags {
        if t.contains('/') {
            let h = t.split('/').collect::<Vec<_>>().join("|");
            if !hierarchical.contains(&h) {
                hierarchical.push(h);
            }
        }
    }
    bag(&mut line, "lr:hierarchicalSubject", &hierarchical, "Bag");
    if let Some(r) = d.rating {
        prop(&mut line, "xmp:Rating", Some(r.to_string()));
    }
    if let Some(wall) = d.wall_ms {
        let date = xmp_date(wall, d.offset_minutes);
        prop(&mut line, "xmp:CreateDate", Some(date.clone()));
        prop(&mut line, "exif:DateTimeOriginal", Some(date.clone()));
        prop(&mut line, "photoshop:DateCreated", Some(date));
    }
    if let Some(m) = d.modified_utc_ms {
        prop(&mut line, "xmp:ModifyDate", Some(instant(m)));
    }
    if let (Some(lat), Some(lon)) = (d.latitude, d.longitude) {
        prop(&mut line, "exif:GPSLatitude", Some(xmp_coordinate(lat, true)));
        prop(&mut line, "exif:GPSLongitude", Some(xmp_coordinate(lon, false)));
    }
    prop(&mut line, "photoshop:City", d.city.clone());
    prop(&mut line, "photoshop:State", d.state.clone());
    prop(&mut line, "photoshop:Country", d.country.clone());
    prop(&mut line, "tiff:Make", d.make.clone());
    prop(&mut line, "tiff:Model", d.model.clone());
    prop(&mut line, "exifEX:LensModel", d.lens.clone());
    if let Some(f) = d.f_number {
        prop(&mut line, "exif:FNumber", Some(rational(f)));
    }
    if let Some(f) = d.focal_length {
        prop(&mut line, "exif:FocalLength", Some(rational(f)));
    }
    prop(&mut line, "exif:ExposureTime", d.exposure_time.clone());
    if let Some(iso) = d.iso {
        bag(&mut line, "exif:ISOSpeedRatings", &[iso.to_string()], "Seq");
    }
    prop(&mut line, "tiff:Orientation", d.orientation.map(|o| o.to_string()));

    if !d.people.is_empty() {
        line("<mwg-rs:Regions rdf:parseType=\"Resource\">".into());
        if let (Some(w), Some(h)) = (d.regions_width, d.regions_height) {
            line(format!("  <mwg-rs:AppliedToDimensions stDim:w=\"{w}\" stDim:h=\"{h}\" stDim:unit=\"pixel\"/>"));
        }
        line("  <mwg-rs:RegionList>".into());
        line("    <rdf:Bag>".into());
        for p in &d.people {
            line("      <rdf:li rdf:parseType=\"Resource\">".into());
            if let Some(name) = p.name.as_ref().filter(|n| !n.is_empty()) {
                line(format!("        <mwg-rs:Name>{}</mwg-rs:Name>", escape(name)));
            }
            line("        <mwg-rs:Type>Face</mwg-rs:Type>".into());
            line(format!(
                "        <mwg-rs:Area stArea:x=\"{}\" stArea:y=\"{}\" stArea:w=\"{}\" stArea:h=\"{}\" stArea:unit=\"normalized\"/>",
                number(p.center_x), number(p.center_y), number(p.width), number(p.height)
            ));
            if let Some(id) = &p.person_id {
                line(format!("        <bunkerli:PersonId>{}</bunkerli:PersonId>", escape(id)));
            }
            line("      </rdf:li>".into());
        }
        line("    </rdf:Bag>".into());
        line("  </mwg-rs:RegionList>".into());
        line("</mwg-rs:Regions>".into());
    }

    prop(&mut line, "bunkerli:Source", Some(d.source.clone()));
    prop(&mut line, "bunkerli:DateSource", d.date_source.clone());
    if let Some(v) = d.imported_at_utc_ms {
        prop(&mut line, "bunkerli:ImportedAt", Some(instant(v)));
    }
    if let Some(v) = d.created_at_utc_ms {
        prop(&mut line, "bunkerli:CreatedAtUtc", Some(instant(v)));
    }
    prop(&mut line, "bunkerli:OriginalFileName", d.original_file_name.clone());
    prop(&mut line, "bunkerli:OriginalPath", d.original_path.clone());
    prop(&mut line, "bunkerli:ImmichId", d.immich_id.clone());
    prop(&mut line, "bunkerli:Checksum", d.checksum.clone());
    prop(&mut line, "bunkerli:DeviceAssetId", d.device_asset_id.clone());
    prop(&mut line, "bunkerli:DeviceId", d.device_id.clone());
    prop(&mut line, "bunkerli:Visibility", d.visibility.clone());
    if let Some(a) = d.archived {
        prop(&mut line, "bunkerli:Archived", Some(a.to_string()));
    }
    prop(&mut line, "GCamera:BurstID", d.stack_id.clone());
    if d.stack_id.is_some() {
        prop(&mut line, "GCamera:BurstPrimary", Some(if d.stack_primary == Some(true) { "1" } else { "0" }.into()));
    }
    prop(&mut line, "bunkerli:StackCount", d.stack_count.map(|c| c.to_string()));
    if let Some(s) = d.duration_seconds {
        prop(&mut line, "bunkerli:DurationSeconds", Some(number(s)));
    }
    prop(&mut line, "bunkerli:ImmichJson", d.raw_json.clone());

    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Bunkerli Photos\">\n\
  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
    <rdf:Description rdf:about=\"\"\n\
      xmlns:dc=\"http://purl.org/dc/elements/1.1/\"\n\
      xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n\
      xmlns:exif=\"http://ns.adobe.com/exif/1.0/\"\n\
      xmlns:exifEX=\"http://cipa.jp/exif/1.0/\"\n\
      xmlns:tiff=\"http://ns.adobe.com/tiff/1.0/\"\n\
      xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\"\n\
      xmlns:lr=\"http://ns.adobe.com/lightroom/1.0/\"\n\
      xmlns:mwg-rs=\"http://www.metadataworkinggroup.com/schemas/regions/\"\n\
      xmlns:stArea=\"http://ns.adobe.com/xmp/sType/Area#\"\n\
      xmlns:stDim=\"http://ns.adobe.com/xap/1.0/sType/Dimensions#\"\n\
      xmlns:GCamera=\"{GOOGLE_CAMERA_NAMESPACE}\"\n\
      xmlns:bunkerli=\"{BUNKERLI_NAMESPACE}\">\n\
{out}\
    </rdf:Description>\n\
  </rdf:RDF>\n\
</x:xmpmeta>\n\
<?xpacket end=\"w\"?>\n"
    )
}

fn leaf(name: &str, value: String) -> Node {
    Node::Element(Element { name: name.into(), attrs: Vec::new(), children: vec![Node::Text(value)], self_closing: false })
}

/// The few things the viewer shows, read back out of a sidecar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XmpSummary {
    pub device_asset_id: Option<String>,
    /// The name the photo came with (`bunkerli:OriginalFileName`); its file in the library is named
    /// by its id.
    pub original_file_name: Option<String>,
    pub description: Option<String>,
    pub place: Option<String>,
    /// The city (else the state) and the country, e.g. "Venice, Italy".
    pub area: Option<String>,
    pub camera: Option<String>,
    pub tags: Vec<String>,
    pub people: Vec<String>,
    pub rating: Option<i64>,
    pub date_source: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub stack_id: Option<String>,
    pub stack_primary: bool,
}

impl XmpSummary {
    pub fn is_empty(&self) -> bool {
        self.description.is_none() && self.place.is_none() && self.camera.is_none() && self.tags.is_empty() && self.people.is_empty()
    }
}

use super::is_valid_coordinate;

pub fn parse_xmp_summary(xml: &str) -> Option<XmpSummary> {
    let doc = Document::parse(xml)?;
    let all = doc.root_elements();
    let named = |name: &str| all.iter().copied().filter(move |e| e.name == name).collect::<Vec<_>>();
    let text = |name: &str| -> Option<String> {
        let v = named(name).first().map(|e| e.text().trim().to_string())?;
        if v.is_empty() { None } else { Some(v) }
    };
    let items = |name: &str| -> Vec<String> {
        let mut out = Vec::new();
        for bag in named(name) {
            let mut inner = Vec::new();
            bag.descendants(&mut inner);
            for li in inner.into_iter().filter(|e| e.name == "rdf:li") {
                out.push(li.text().trim().to_string());
            }
        }
        out
    };
    let latitude = parse_xmp_coordinate(text("exif:GPSLatitude").as_deref());
    let longitude = parse_xmp_coordinate(text("exif:GPSLongitude").as_deref());
    let located = is_valid_coordinate(latitude, longitude);
    let join = |parts: Vec<Option<String>>, sep: &str| parts.into_iter().flatten().collect::<Vec<_>>().join(sep);
    let place = join(vec![text("photoshop:City"), text("photoshop:State"), text("photoshop:Country")], ", ");
    let area = join(vec![text("photoshop:City").or_else(|| text("photoshop:State")), text("photoshop:Country")], ", ");
    let camera = join(vec![text("tiff:Make"), text("tiff:Model")], " ");
    let description = named("dc:description").first().and_then(|d| {
        let mut inner = Vec::new();
        d.descendants(&mut inner);
        inner.into_iter().find(|e| e.name == "rdf:li").map(|li| li.text().trim().to_string())
    });
    Some(XmpSummary {
        device_asset_id: text("bunkerli:DeviceAssetId"),
        original_file_name: text("bunkerli:OriginalFileName"),
        description,
        place: if place.is_empty() { None } else { Some(place) },
        area: if area.is_empty() { None } else { Some(area) },
        camera: if camera.is_empty() { None } else { Some(camera) },
        tags: items("dc:subject"),
        people: named("mwg-rs:Name").iter().map(|n| n.text().trim().to_string()).filter(|n| !n.is_empty()).collect(),
        rating: text("xmp:Rating").and_then(|r| r.trim().parse().ok()),
        date_source: text("bunkerli:DateSource"),
        latitude: if located { latitude } else { None },
        longitude: if located { longitude } else { None },
        stack_id: text("GCamera:BurstID").or_else(|| text("bunkerli:StackId")),
        stack_primary: text("GCamera:BurstPrimary").as_deref() == Some("1") || text("bunkerli:StackPrimary").as_deref() == Some("true"),
    })
}

fn edit_description(xml: &str, replaced: &[&str], add: impl FnOnce(&mut Element)) -> Option<String> {
    let mut doc = Document::parse(xml)?;
    let description = doc.description_mut()?;
    description.children.retain(|n| !matches!(n, Node::Element(e) if replaced.contains(&e.name.as_str())));
    add(description);
    Some(doc.to_xml_string())
}

/// Rewrites just the stack of an already-written sidecar, as Google Camera's burst properties,
/// leaving everything else as parsed. Stack properties written by older versions are removed so
/// the two can't disagree. None for `stack_id` takes the photo out of any stack.
pub fn with_stack(xml: &str, stack_id: Option<&str>, primary: bool) -> Option<String> {
    edit_description(xml, &["GCamera:BurstID", "GCamera:BurstPrimary", "bunkerli:StackId", "bunkerli:StackPrimary", "bunkerli:StackCount"], |d| {
        if let Some(id) = stack_id {
            if !d.attrs.iter().any(|(k, _, _)| k == "xmlns:GCamera") {
                d.attrs.push(("xmlns:GCamera".into(), GOOGLE_CAMERA_NAMESPACE.into(), '"'));
            }
            d.children.push(leaf("GCamera:BurstID", id.into()));
            d.children.push(leaf("GCamera:BurstPrimary", if primary { "1" } else { "0" }.into()));
        }
    })
}

/// The sidecar with the photo's user rotation (`bunkerli:Rotation`, degrees clockwise on top of the
/// camera's own orientation, which `tiff:Orientation` keeps); a quarter-turn count of 0 removes it.
pub fn with_rotation(xml: &str, quarter_turns: i64) -> Option<String> {
    edit_description(xml, &["bunkerli:Rotation"], |d| {
        let turns = quarter_turns & 3;
        if turns != 0 {
            d.children.push(leaf("bunkerli:Rotation", (turns * 90).to_string()));
        }
    })
}

/// The sidecar with `bunkerli:OriginalFileName` set to `name`, leaving everything else as parsed.
pub fn with_original_file_name(xml: &str, name: &str) -> Option<String> {
    edit_description(xml, &["bunkerli:OriginalFileName"], |d| d.children.push(leaf("bunkerli:OriginalFileName", name.into())))
}

/// Rewrites just the `xmp:Rating` property, leaving everything else as parsed. None removes the
/// property; otherwise it replaces whatever was there.
pub fn with_rating(xml: &str, rating: Option<i64>) -> Option<String> {
    edit_description(xml, &["xmp:Rating"], |d| {
        if let Some(r) = rating {
            d.children.push(leaf("xmp:Rating", r.to_string()));
        }
    })
}

/// The sidecar with every property of `from`, another sidecar of the same photo, that it has no
/// value for (as an element or an attribute of any `rdf:Description`), leaving what it has as
/// parsed. None when it already has all of them, or either can't be read.
pub fn with_missing(xml: &str, from: &str) -> Option<String> {
    with_missing_except(xml, from, &[])
}

/// [`with_missing`] leaving out the properties named in `except`.
pub fn with_missing_except(xml: &str, from: &str, except: &[&str]) -> Option<String> {
    let mut source = Document::parse(from)?;
    let theirs = source.description_mut()?.clone();
    let mut doc = Document::parse(xml)?;
    let mut have: std::collections::HashSet<String> = std::collections::HashSet::new();
    for d in doc.root_elements().into_iter().filter(|e| e.name == "rdf:Description") {
        have.extend(d.attrs.iter().map(|(k, _, _)| k.clone()));
        have.extend(d.children.iter().filter_map(|c| match c {
            Node::Element(e) => Some(e.name.clone()),
            _ => None,
        }));
    }
    let missing: Vec<Node> = theirs.children.iter().filter(|c| matches!(c, Node::Element(e) if !have.contains(&e.name) && !except.contains(&e.name.as_str()))).cloned().collect();
    if missing.is_empty() {
        return None;
    }
    let description = doc.description_mut()?;
    for (k, v, q) in &theirs.attrs {
        if k.starts_with("xmlns:") && !description.attrs.iter().any(|(a, _, _)| a == k) {
            description.attrs.push((k.clone(), v.clone(), *q));
        }
    }
    description.children.extend(missing);
    Some(doc.to_xml_string())
}

/// The sidecar with the properties named in `names` taken from `from` (another sidecar of the same
/// photo): its own are removed, and `from`'s, where it has them, put in their place.
pub fn with_replaced(xml: &str, from: &str, names: &[&str]) -> Option<String> {
    let mut source = Document::parse(from)?;
    let theirs = source.description_mut()?.clone();
    let taken: Vec<Node> = theirs.children.iter().filter(|c| matches!(c, Node::Element(e) if names.contains(&e.name.as_str()))).cloned().collect();
    edit_description(xml, names, |d| {
        for (k, v, q) in &theirs.attrs {
            if k.starts_with("xmlns:") && !d.attrs.iter().any(|(a, _, _)| a == k) {
                d.attrs.push((k.clone(), v.clone(), *q));
            }
        }
        d.children.extend(taken);
    })
}

/// The sidecar without the properties named in `names`.
pub fn without(xml: &str, names: &[&str]) -> Option<String> {
    edit_description(xml, names, |_| {})
}

/// The names of the properties the sidecar has, as elements of any `rdf:Description`.
pub fn property_names(xml: &str) -> std::collections::BTreeSet<String> {
    let Some(doc) = Document::parse(xml) else { return Default::default() };
    doc.root_elements()
        .into_iter()
        .filter(|e| e.name == "rdf:Description")
        .flat_map(|d| {
            d.children.iter().filter_map(|c| match c {
                Node::Element(e) => Some(e.name.clone()),
                _ => None,
            })
        })
        .collect()
}

/// The text of the first element called `name` (as written, with its prefix) in `xml`.
pub fn element_text(xml: &str, name: &str) -> Option<String> {
    let doc = Document::parse(xml)?;
    doc.root_elements().into_iter().find(|e| e.name == name).map(|e| e.text())
}

pub fn element_attr(xml: &str, name: &str, attr: &str) -> Option<String> {
    let doc = Document::parse(xml)?;
    doc.root_elements().into_iter().find(|e| e.name == name)?.attrs.iter().find(|(k, _, _)| k == attr).map(|(_, v, _)| v.clone())
}

pub fn element_count(xml: &str, name: &str) -> usize {
    Document::parse(xml).map(|d| d.root_elements().into_iter().filter(|e| e.name == name).count()).unwrap_or(0)
}
