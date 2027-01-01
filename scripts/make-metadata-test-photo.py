import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path

W, H = 3000, 2250
out = Path(sys.argv[1] if len(sys.argv) > 1 else "test-assets/kitchen-sink.jpg")
out.parent.mkdir(parents=True, exist_ok=True)

faces = [
    ("Alice Example", 0.25, 0.42, 0.14, 0.19),
    ("Bob Example", 0.52, 0.40, 0.13, 0.18),
    ("Carol Example", 0.78, 0.44, 0.15, 0.20),
]


def pixel_rows():
    for y in range(H):
        row = bytearray(W * 3)
        for x in range(0, W, 1):
            i = x * 3
            row[i] = 40 + (x * 180) // W
            row[i + 1] = 60 + (y * 150) // H
            row[i + 2] = 200 - (x * 120) // W
        yield y, row


def draw(rows):
    def disc(cx, cy, rx, ry, colour):
        for y in range(max(0, int(cy - ry)), min(H, int(cy + ry) + 1)):
            span = rx * math.sqrt(max(0.0, 1 - ((y - cy) / ry) ** 2))
            for x in range(max(0, int(cx - span)), min(W, int(cx + span) + 1)):
                i = x * 3
                rows[y][i : i + 3] = bytes(colour)

    for _, fx, fy, fw, fh in faces:
        cx, cy, rx, ry = fx * W, fy * H, fw * W / 2, fh * H / 2
        disc(cx, cy, rx, ry, (240, 200, 160))
        disc(cx - rx * 0.4, cy - ry * 0.15, rx * 0.12, ry * 0.08, (30, 30, 30))
        disc(cx + rx * 0.4, cy - ry * 0.15, rx * 0.12, ry * 0.08, (30, 30, 30))
        disc(cx, cy + ry * 0.45, rx * 0.35, ry * 0.08, (170, 60, 60))
        disc(cx, cy + ry * 2.2, rx * 1.3, ry * 1.5, (60, 90, 60))


rows = [bytearray() for _ in range(H)]
for y, row in pixel_rows():
    rows[y] = row
draw(rows)

tmp = Path(tempfile.mkdtemp())
ppm = tmp / "base.ppm"
with ppm.open("wb") as f:
    f.write(f"P6\n{W} {H}\n255\n".encode())
    for row in rows:
        f.write(row)
subprocess.run(["sips", "-s", "format", "jpeg", "-s", "formatOptions", "90", str(ppm), "--out", str(out)], check=True, capture_output=True)
thumb = tmp / "thumb.jpg"
subprocess.run(["sips", "-Z", "160", "-s", "format", "jpeg", str(out), "--out", str(thumb)], check=True, capture_output=True)

meta = {
    "SourceFile": str(out),
    "IFD0:Make": "Bunkerli Test Optics",
    "IFD0:Model": "Kitchen Sink 9000",
    "IFD0:Software": "Bunkerli metadata fixture 1.0",
    "IFD0:Artist": "Jane Q. Photographer",
    "IFD0:Copyright": "© 2024 Jane Q. Photographer. All rights reserved.",
    "IFD0:ImageDescription": "EXIF description: three friends at the Eiffel Tower",
    "IFD0:Orientation#": 1,
    "IFD0:XResolution": 72,
    "IFD0:YResolution": 72,
    "IFD0:ResolutionUnit#": 2,
    "IFD0:YCbCrPositioning#": 1,
    "IFD0:ModifyDate": "2024:07:14 18:05:44",
    "IFD0:HostComputer": "Fixture-Mac.local",
    "IFD0:DocumentName": "kitchen-sink.jpg",
    "IFD0:XPTitle": "Windows title: Eiffel Tower trio",
    "IFD0:XPComment": "Windows comment: a comment",
    "IFD0:XPAuthor": "Jane Q. Photographer",
    "IFD0:XPKeywords": "windows;keywords;eiffel",
    "IFD0:XPSubject": "Windows subject",
    "IFD0:Rating": 4,
    "IFD0:RatingPercent": 75,
    "ExifIFD:ExposureTime": "1/250",
    "ExifIFD:FNumber": 1.8,
    "ExifIFD:ExposureProgram#": 2,
    "ExifIFD:ISO": 125,
    "ExifIFD:SensitivityType#": 2,
    "ExifIFD:RecommendedExposureIndex": 125,
    "ExifIFD:ExifVersion": "0232",
    "ExifIFD:DateTimeOriginal": "2024:07:14 15:32:08",
    "ExifIFD:CreateDate": "2024:07:14 15:32:08",
    "ExifIFD:OffsetTime": "+02:00",
    "ExifIFD:OffsetTimeOriginal": "+02:00",
    "ExifIFD:OffsetTimeDigitized": "+02:00",
    "ExifIFD:SubSecTime": "12",
    "ExifIFD:SubSecTimeOriginal": "123",
    "ExifIFD:SubSecTimeDigitized": "123",
    "ExifIFD:ShutterSpeedValue": "1/250",
    "ExifIFD:ApertureValue": 1.8,
    "ExifIFD:BrightnessValue": 6.5,
    "ExifIFD:ExposureCompensation": -0.3,
    "ExifIFD:MaxApertureValue": 1.6,
    "ExifIFD:SubjectDistance": 4.2,
    "ExifIFD:MeteringMode#": 5,
    "ExifIFD:LightSource#": 9,
    "ExifIFD:Flash#": 16,
    "ExifIFD:FocalLength": 6.86,
    "ExifIFD:FocalLengthIn35mmFormat": 24,
    "ExifIFD:SubjectArea": "1500 1125 600 400",
    "ExifIFD:UserComment": "EXIF user comment: every field filled in",
    "ExifIFD:ColorSpace#": 1,
    "ExifIFD:ExifImageWidth": W,
    "ExifIFD:ExifImageHeight": H,
    "ExifIFD:FocalPlaneXResolution": 3000,
    "ExifIFD:FocalPlaneYResolution": 3000,
    "ExifIFD:FocalPlaneResolutionUnit#": 2,
    "ExifIFD:SensingMethod#": 2,
    "ExifIFD:FileSource#": 3,
    "ExifIFD:SceneType#": 1,
    "ExifIFD:CustomRendered#": 0,
    "ExifIFD:ExposureMode#": 0,
    "ExifIFD:WhiteBalance#": 0,
    "ExifIFD:DigitalZoomRatio": 1,
    "ExifIFD:SceneCaptureType#": 0,
    "ExifIFD:GainControl#": 1,
    "ExifIFD:Contrast#": 0,
    "ExifIFD:Saturation#": 0,
    "ExifIFD:Sharpness#": 0,
    "ExifIFD:SubjectDistanceRange#": 3,
    "ExifIFD:ImageUniqueID": "0123456789abcdef0123456789abcdef",
    "ExifIFD:OwnerName": "Jane Q. Photographer",
    "ExifIFD:SerialNumber": "BODY-0001",
    "ExifIFD:LensInfo": "2.2 9.6 1.6 2.8",
    "ExifIFD:LensMake": "Bunkerli Test Optics",
    "ExifIFD:LensModel": "Kitchen Sink 24mm f/1.8",
    "ExifIFD:LensSerialNumber": "LENS-0001",
    "ExifIFD:CompositeImage#": 1,
    "ExifIFD:Gamma": 2.2,
    "GPS:GPSVersionID": "2 3 0 0",
    "GPS:GPSLatitudeRef#": "N",
    "GPS:GPSLatitude": 48.858370,
    "GPS:GPSLongitudeRef#": "E",
    "GPS:GPSLongitude": 2.294481,
    "GPS:GPSAltitudeRef#": 0,
    "GPS:GPSAltitude": 35.4,
    "GPS:GPSTimeStamp": "13:32:08",
    "GPS:GPSSatellites": "9",
    "GPS:GPSStatus#": "A",
    "GPS:GPSMeasureMode#": 3,
    "GPS:GPSDOP": 1.2,
    "GPS:GPSSpeedRef#": "K",
    "GPS:GPSSpeed": 3.5,
    "GPS:GPSTrackRef#": "T",
    "GPS:GPSTrack": 123.4,
    "GPS:GPSImgDirectionRef#": "T",
    "GPS:GPSImgDirection": 215.6,
    "GPS:GPSMapDatum": "WGS-84",
    "GPS:GPSDestLatitudeRef": "N",
    "GPS:GPSDestLatitude": 48.8606,
    "GPS:GPSDestLongitudeRef": "E",
    "GPS:GPSDestLongitude": 2.3376,
    "GPS:GPSDestBearingRef#": "T",
    "GPS:GPSDestBearing": 70.0,
    "GPS:GPSDestDistanceRef#": "K",
    "GPS:GPSDestDistance": 3.1,
    "GPS:GPSProcessingMethod": "GPS",
    "GPS:GPSAreaInformation": "Champ de Mars",
    "GPS:GPSDateStamp": "2024:07:14",
    "GPS:GPSDifferential#": 0,
    "GPS:GPSHPositioningError": 4.5,
    "IPTC:CodedCharacterSet": "UTF8",
    "IPTC:EnvelopeRecordVersion": 4,
    "IPTC:ApplicationRecordVersion": 4,
    "IPTC:ObjectName": "Eiffel Tower trio",
    "IPTC:EditStatus": "Final",
    "IPTC:Urgency": 3,
    "IPTC:Category": "TRV",
    "IPTC:SupplementalCategories": ["Travel", "Landmarks"],
    "IPTC:FixtureIdentifier": "FIX-1",
    "IPTC:Keywords": ["eiffel tower", "paris", "friends", "fixture", "日本語タグ", "émoji 🗼"],
    "IPTC:ContentLocationCode": "FRA",
    "IPTC:ContentLocationName": "France",
    "IPTC:ReleaseDate": "2024:07:15",
    "IPTC:ReleaseTime": "08:00:00+0200",
    "IPTC:ExpirationDate": "2034:07:15",
    "IPTC:ExpirationTime": "08:00:00+0200",
    "IPTC:SpecialInstructions": "IPTC special instructions",
    "IPTC:ActionAdvised#": 1,
    "IPTC:ReferenceService": "Bunkerli wire",
    "IPTC:ReferenceDate": "2024:07:14",
    "IPTC:ReferenceNumber": "00000042",
    "IPTC:DateCreated": "2024:07:14",
    "IPTC:TimeCreated": "15:32:08+0200",
    "IPTC:DigitalCreationDate": "2024:07:14",
    "IPTC:DigitalCreationTime": "15:32:08+0200",
    "IPTC:OriginatingProgram": "Bunkerli fixture generator",
    "IPTC:ProgramVersion": "1.0",
    "IPTC:ObjectCycle": "a",
    "IPTC:By-line": "Jane Q. Photographer",
    "IPTC:By-lineTitle": "Staff Photographer",
    "IPTC:City": "Paris",
    "IPTC:Sub-location": "Champ de Mars",
    "IPTC:Province-State": "Île-de-France",
    "IPTC:Country-PrimaryLocationCode": "FRA",
    "IPTC:Country-PrimaryLocationName": "France",
    "IPTC:OriginalTransmissionReference": "TX-2024-0714",
    "IPTC:Headline": "Three friends under the tower",
    "IPTC:Credit": "Jane Q. Photographer / Bunkerli",
    "IPTC:Source": "Bunkerli test fixture",
    "IPTC:CopyrightNotice": "© 2024 Jane Q. Photographer",
    "IPTC:Contact": "jane@example.com",
    "IPTC:Caption-Abstract": "IPTC caption: three friends at the Eiffel Tower on a summer afternoon",
    "IPTC:Writer-Editor": "John Editor",
    "IPTC:ImageType": "2C",
    "IPTC:ImageOrientation": "L",
    "IPTC:LanguageIdentifier": "en",
    "XMP-dc:Title": "XMP title: Eiffel Tower trio",
    "XMP-dc:Description": "XMP description: three friends at the Eiffel Tower on a summer afternoon",
    "XMP-dc:Subject": ["eiffel tower", "paris", "friends", "fixture", "日本語タグ", "émoji 🗼"],
    "XMP-dc:Creator": ["Jane Q. Photographer", "Second Creator"],
    "XMP-dc:Rights": "© 2024 Jane Q. Photographer. All rights reserved.",
    "XMP-dc:Publisher": ["Bunkerli Press"],
    "XMP-dc:Contributor": ["Contributor One"],
    "XMP-dc:Language": ["en", "fr"],
    "XMP-dc:Format": "image/jpeg",
    "XMP-dc:Type": ["StillImage"],
    "XMP-dc:Source": "Bunkerli test fixture",
    "XMP-dc:Identifier": "urn:bunkerli:fixture:kitchen-sink",
    "XMP-dc:Relation": ["urn:bunkerli:fixture:related"],
    "XMP-dc:Coverage": "Paris, 2024",
    "XMP-dc:Date": ["2024:07:14 15:32:08+02:00"],
    "XMP-xmp:Rating": 4,
    "XMP-xmp:Label": "Blue",
    "XMP-xmp:CreateDate": "2024:07:14 15:32:08.123+02:00",
    "XMP-xmp:ModifyDate": "2024:07:14 18:05:44+02:00",
    "XMP-xmp:MetadataDate": "2024:07:14 18:05:44+02:00",
    "XMP-xmp:CreatorTool": "Bunkerli fixture generator",
    "XMP-xmp:Nickname": "kitchen sink",
    "XMP-xmp:Identifier": ["kitchen-sink-1"],
    "XMP-xmp:BaseURL": "https://example.com/photos/",
    "XMP-xmp:Advisory": ["xmp:Rating"],
    "XMP-photoshop:City": "Paris",
    "XMP-photoshop:State": "Île-de-France",
    "XMP-photoshop:Country": "France",
    "XMP-photoshop:Headline": "Three friends under the tower",
    "XMP-photoshop:Credit": "Jane Q. Photographer / Bunkerli",
    "XMP-photoshop:Source": "Bunkerli test fixture",
    "XMP-photoshop:Instructions": "Photoshop instructions",
    "XMP-photoshop:AuthorsPosition": "Staff Photographer",
    "XMP-photoshop:CaptionWriter": "John Editor",
    "XMP-photoshop:Category": "TRV",
    "XMP-photoshop:SupplementalCategories": ["Travel", "Landmarks"],
    "XMP-photoshop:TransmissionReference": "TX-2024-0714",
    "XMP-photoshop:DateCreated": "2024:07:14 15:32:08+02:00",
    "XMP-photoshop:Urgency": 3,
    "XMP-photoshop:ColorMode#": 3,
    "XMP-photoshop:ICCProfileName": "sRGB IEC61966-2.1",
    "XMP-exif:DateTimeOriginal": "2024:07:14 15:32:08.123+02:00",
    "XMP-exif:DateTimeDigitized": "2024:07:14 15:32:08.123+02:00",
    "XMP-exif:GPSLatitude": "48,51.5022N",
    "XMP-exif:GPSLongitude": "2,17.66886E",
    "XMP-exif:GPSAltitude": 35.4,
    "XMP-exif:GPSAltitudeRef#": 0,
    "XMP-exif:UserComment": "XMP user comment",
    "XMP-exif:ExposureTime": "1/250",
    "XMP-exif:FNumber": 1.8,
    "XMP-exif:ISO": 125,
    "XMP-exif:FocalLength": 6.86,
    "XMP-exif:FocalLengthIn35mmFormat": 24,
    "XMP-exifEX:LensModel": "Kitchen Sink 24mm f/1.8",
    "XMP-tiff:Make": "Bunkerli Test Optics",
    "XMP-tiff:Model": "Kitchen Sink 9000",
    "XMP-tiff:Orientation#": 1,
    "XMP-tiff:Software": "Bunkerli metadata fixture 1.0",
    "XMP-tiff:Artist": "Jane Q. Photographer",
    "XMP-tiff:Copyright": "© 2024 Jane Q. Photographer",
    "XMP-tiff:ImageDescription": "TIFF image description",
    "XMP-aux:SerialNumber": "BODY-0001",
    "XMP-aux:Lens": "Kitchen Sink 24mm f/1.8",
    "XMP-aux:LensInfo": "2.2 9.6 1.6 2.8",
    "XMP-aux:LensID": 1,
    "XMP-aux:OwnerName": "Jane Q. Photographer",
    "XMP-aux:ImageNumber": 42,
    "XMP-aux:Firmware": "1.0.0",
    "XMP-xmpRights:Marked": True,
    "XMP-xmpRights:UsageTerms": "Free to use for testing only",
    "XMP-xmpRights:WebStatement": "https://example.com/license",
    "XMP-xmpRights:Owner": ["Jane Q. Photographer"],
    "XMP-xmpRights:Certificate": "https://example.com/cert",
    "XMP-xmpMM:DocumentID": "xmp.did:00000000-0000-4000-8000-000000000001",
    "XMP-xmpMM:InstanceID": "xmp.iid:00000000-0000-4000-8000-000000000002",
    "XMP-xmpMM:OriginalDocumentID": "xmp.did:00000000-0000-4000-8000-000000000001",
    "XMP-xmpMM:VersionID": "1",
    "XMP-xmpMM:PreservedFileName": "kitchen-sink-original.jpg",
    "XMP-xmpMM:RenditionClass": "default",
    "XMP-xmpMM:ManageUI": "https://example.com/manage",
    "XMP-iptcCore:CountryCode": "FR",
    "XMP-iptcCore:Location": "Champ de Mars",
    "XMP-iptcCore:IntellectualGenre": "Travel",
    "XMP-iptcCore:Scene": ["011900"],
    "XMP-iptcCore:SubjectCode": ["01000000"],
    "XMP-iptcCore:CreatorContactInfo": {
        "CiAdrCity": "Paris",
        "CiAdrCtry": "France",
        "CiAdrExtadr": "1 Rue Example",
        "CiAdrPcode": "75007",
        "CiAdrRegion": "Île-de-France",
        "CiEmailWork": "jane@example.com",
        "CiTelWork": "+33 1 23 45 67 89",
        "CiUrlWork": "https://example.com",
    },
    "XMP-iptcExt:PersonInImage": ["Alice Example", "Bob Example", "Carol Example"],
    "XMP-iptcExt:LocationShown": [
        {
            "City": "Paris",
            "CountryCode": "FR",
            "CountryName": "France",
            "ProvinceState": "Île-de-France",
            "Sublocation": "Champ de Mars",
            "WorldRegion": "Europe",
            "LocationId": ["wikidata:Q243"],
            "GPSLatitude": 48.85837,
            "GPSLongitude": 2.294481,
            "GPSAltitude": 35,
        }
    ],
    "XMP-iptcExt:LocationCreated": [
        {"City": "Paris", "CountryCode": "FR", "CountryName": "France", "ProvinceState": "Île-de-France", "Sublocation": "Champ de Mars"}
    ],
    "XMP-iptcExt:Event": "Summer 2024 trip",
    "XMP-iptcExt:DigitalSourceType": "http://cv.iptc.org/newscodes/digitalsourcetype/digitalCapture",
    "XMP-iptcCore:AltTextAccessibility": "Three smiling people standing in front of the Eiffel Tower",
    "XMP-iptcCore:ExtDescrAccessibility": "A long accessibility description of the scene",
    "XMP-iptcExt:ArtworkOrObject": [{"AOTitle": "Eiffel Tower", "AOCreator": ["Gustave Eiffel"], "AODateCreated": "1889", "AOSource": "Paris"}],
    "XMP-iptcExt:ImageRegion": [
        {
            "Name": "Alice Example",
            "RegionBoundary": {"RbShape": "rectangle", "RbUnit": "relative", "RbX": 0.18, "RbY": 0.325, "RbW": 0.14, "RbH": 0.19},
            "PersonInImage": ["Alice Example"],
        }
    ],
    "XMP-plus:ImageSupplier": [{"ImageSupplierName": "Bunkerli Stock"}],
    "XMP-plus:ImageCreator": [{"ImageCreatorName": "Jane Q. Photographer"}],
    "XMP-plus:CopyrightOwner": [{"CopyrightOwnerName": "Jane Q. Photographer"}],
    "XMP-plus:Licensor": [{"LicensorName": "Bunkerli Licensing", "LicensorEmail": "license@example.com"}],
    "XMP-plus:ModelReleaseStatus#": "MR-NON",
    "XMP-plus:PropertyReleaseStatus#": "PR-NON",
    "XMP-lr:HierarchicalSubject": ["Places|France|Paris|Eiffel Tower", "People|Friends", "Events|Summer 2024"],
    "XMP-mwg-kw:KeywordInfo": {
        "Hierarchy": [
            {"Keyword": "Places", "Children": [{"Keyword": "France", "Children": [{"Keyword": "Paris", "Children": [{"Keyword": "Eiffel Tower"}]}]}]},
            {"Keyword": "People", "Children": [{"Keyword": "Friends"}]},
        ]
    },
    "XMP-mwg-rs:RegionInfo": {
        "AppliedToDimensions": {"W": W, "H": H, "Unit": "pixel"},
        "RegionList": [
            {
                "Name": name,
                "Type": "Face",
                "Description": f"Face of {name}",
                "Area": {"X": x, "Y": y, "W": w, "H": h, "Unit": "normalized"},
            }
            for name, x, y, w, h in faces
        ]
        + [
            {
                "Name": "Eiffel Tower",
                "Type": "Focus",
                "Area": {"X": 0.5, "Y": 0.75, "W": 0.4, "H": 0.3, "Unit": "normalized"},
            }
        ],
    },
    "XMP-MP:RegionInfoMP": {
        "Regions": [
            {"PersonDisplayName": name, "Rectangle": f"{x - w / 2:.4f}, {y - h / 2:.4f}, {w:.4f}, {h:.4f}"}
            for name, x, y, w, h in faces
        ]
    },
    "XMP-microsoft:RatingPercent": 75,
    "XMP-microsoft:LastKeywordXMP": ["eiffel tower", "paris"],
    "XMP-GCamera:BurstID": "FIXTURE_BURST_0001",
    "XMP-GCamera:BurstPrimary": 1,
    "XMP-GPano:UsePanoramaViewer": False,
    "XMP-crs:Version": "15.0",
    "XMP-crs:RawFileName": "kitchen-sink.dng",
    "XMP-crs:WhiteBalance": "As Shot",
    "XMP-crs:Exposure2012": 0.35,
    "XMP-crs:Contrast2012": 10,
    "XMP-crs:Highlights2012": -20,
    "XMP-crs:Shadows2012": 15,
    "XMP-crs:Vibrance": 12,
    "XMP-crs:Saturation": 4,
    "XMP-crs:HasSettings": True,
    "XMP-crs:AlreadyApplied": True,
    "XMP-xmpDM:Artist": "Jane Q. Photographer",
    "XMP-xmpDM:Album": "Summer 2024",
    "XMP-xmpDM:Genre": "Travel",
    "XMP-xmpDM:LogComment": "DM log comment",
    "XMP-xmpDM:ShotName": "Shot 1",
    "XMP-xmpDM:Scene": "Scene 1",
    "XMP-xmpDM:Good": True,
    "XMP-acdsee:Caption": "ACDSee caption",
    "XMP-acdsee:Notes": "ACDSee notes",
    "XMP-acdsee:Author": "Jane Q. Photographer",
    "XMP-acdsee:Rating": 4,
    "XMP-acdsee:Categories": "<Categories><Category Assigned=\"1\">Travel</Category></Categories>",
    "XMP-digiKam:TagsList": ["Places/France/Paris/Eiffel Tower", "People/Friends"],
    "XMP-digiKam:CaptionsAuthorNames": "Jane Q. Photographer",
    "XMP-digiKam:ImageHistory": "<history/>",
    "XMP-mediapro:Event": "Summer 2024 trip",
    "XMP-mediapro:Status": "Final",
    "XMP-mediapro:CatalogSets": ["Trips|Paris"],
    "XMP-prism:PublicationName": "Bunkerli Weekly",
    "XMP-prism:Section": "Travel",
    "XMP-pdf:Keywords": "eiffel tower, paris, friends",
    "XMP-pdf:Producer": "Bunkerli fixture generator",
    "XMP-xmpBJ:JobRef": [{"Name": "Summer 2024", "Id": "job-1", "Url": "https://example.com/job"}],
    "XMP-xmpTPg:NPages": 1,
    "XMP-xmpNote:HasExtendedXMP": "",
    "XMP-bunkerli:Note": "custom-namespace property, should be preserved verbatim or ignored",
    "ICC_Profile:ProfileDescription": "sRGB IEC61966-2.1",
}

meta = {k: v for k, v in meta.items() if not k.startswith(("XMP-bunkerli", "XMP-xmpNote", "ICC_Profile"))}
(tmp / "meta.json").write_text(json.dumps([meta], ensure_ascii=False, indent=1), encoding="utf-8")

cmd = [
    "exiftool",
    "-overwrite_original",
    "-charset", "iptc=UTF8",
    "-charset", "exif=UTF8",
    f"-json={tmp / 'meta.json'}",
    f"-ThumbnailImage<={thumb}",
    "-IFD1:Compression#=6",
    str(out),
]
result = subprocess.run(cmd, capture_output=True, text=True)
print(result.stdout, result.stderr)
