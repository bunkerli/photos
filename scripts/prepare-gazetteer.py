#!/usr/bin/env python3
"""Builds core/crates/bunkerli-photos/assets/gazetteer/cities.bin from the GeoNames cities15000 dump.

scripts/fetch-assets.sh runs it when the file is missing: the data comes from GeoNames, and neither the
repository nor a release of ours holds it. It is CC BY 4.0 (https://www.geonames.org). The dump
changes daily, so there is no sha256 to check; the download date is written next to the output.
--work keeps the downloads in a folder and uses those already there.

File layout (little endian):
  magic "PGZ1", u32 cities, u16 countries, u16 regions, u32 strings_size
  countries: u32 name_offset each
  regions:   u16 country, u32 name_offset each
  cities:    u16 lat, u16 lon, u32 population, u16 country, u16 region, u32 name_offset each
  strings:   NUL-terminated UTF-8
lat and lon are (degrees + 90 or 180) * 65535 / 180 or 360 rounded; region 0xFFFF means none.
"""

import argparse
import datetime
import gzip
import struct
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

BASE = "https://download.geonames.org/export/dump"
MAGIC = b"PGZ1"
NO_REGION = 0xFFFF
FEWEST_CITIES = 10_000


class Strings:
    def __init__(self):
        self.blob = bytearray()
        self.seen = {}

    def add(self, text):
        found = self.seen.get(text)
        if found is not None:
            return found
        offset = len(self.blob)
        self.blob += text.encode("utf-8") + b"\0"
        self.seen[text] = offset
        return offset


def fetch(work, name):
    path = work / name
    if not path.exists():
        part = path.with_name(f"{name}.part")
        with urllib.request.urlopen(f"{BASE}/{name}", timeout=60) as response:
            part.write_bytes(response.read())
        part.replace(path)
    return path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", type=Path)
    parser.add_argument(
        "--out",
        type=Path,
        default=Path(__file__).resolve().parent.parent
        / "core/crates/bunkerli-photos/assets/gazetteer",
    )
    args = parser.parse_args()
    if args.work:
        args.work.mkdir(parents=True, exist_ok=True)
        build(args.work, args.out)
    else:
        with tempfile.TemporaryDirectory() as work:
            build(Path(work), args.out)


def build(work, out_dir):
    with zipfile.ZipFile(fetch(work, "cities15000.zip")) as archive:
        rows = [
            line.split("\t")
            for line in archive.read("cities15000.txt").decode("utf-8").splitlines()
        ]
    if len(rows) < FEWEST_CITIES:
        sys.exit(f"cities15000.zip holds only {len(rows)} cities; GeoNames may have changed its format")
    country_names = {}
    for line in fetch(work, "countryInfo.txt").read_text("utf-8").splitlines():
        if line and not line.startswith("#"):
            fields = line.split("\t")
            country_names[fields[0]] = fields[4]
    region_names = {}
    for line in fetch(work, "admin1CodesASCII.txt").read_text("utf-8").splitlines():
        code, name = line.split("\t")[:2]
        region_names[code] = name

    strings = Strings()
    countries = {}
    regions = {}
    cities = []
    for row in rows:
        code, admin = row[8], row[10]
        country = countries.setdefault(code, len(countries))
        region_key = f"{code}.{admin}"
        region = NO_REGION
        if admin and region_key in region_names:
            region = regions.setdefault(region_key, len(regions))
        lat = round((float(row[4]) + 90) * 65535 / 180)
        lon = round((float(row[5]) + 180) * 65535 / 360)
        cities.append((lat, lon, int(row[14]), country, region, strings.add(row[1])))
    cities.sort(key=lambda city: (city[0], city[1]))

    country_table = [
        strings.add(country_names.get(code, code)) for code in countries
    ]
    region_table = [
        (countries[key.split(".")[0]], strings.add(region_names[key]))
        for key in regions
    ]

    out = bytearray()
    out += MAGIC
    out += struct.pack("<IHHI", len(cities), len(countries), len(regions), len(strings.blob))
    for offset in country_table:
        out += struct.pack("<I", offset)
    for country, offset in region_table:
        out += struct.pack("<HI", country, offset)
    for city in cities:
        out += struct.pack("<HHIHHI", *city)
    out += strings.blob

    out_dir.mkdir(parents=True, exist_ok=True)
    part = out_dir / "cities.bin.part"
    part.write_bytes(out)
    part.replace(out_dir / "cities.bin")
    (out_dir / "SOURCE.txt").write_text(
        "GeoNames cities15000 (https://www.geonames.org), CC BY 4.0.\n"
        f"Downloaded {datetime.date.today().isoformat()}; built by scripts/prepare-gazetteer.py.\n"
    )
    print(
        f"{len(cities)} cities, {len(countries)} countries, {len(regions)} regions; "
        f"{len(out)} bytes, {len(gzip.compress(bytes(out)))} gzipped"
    )


if __name__ == "__main__":
    main()
