#!/usr/bin/env python3
"""Writes build/screenshot-report.html: every screenshot (golden) test (tests/ui/snapshots.sh),
grouped by app, environment and test case, with the capture and diff for any golden that failed
in the last run. Goldens: tests/ui/goldens/<environment>/<app>.<screen>.png, one environment per
platform and version (a developer's Mac, the CI runner). Results: build/snapshot-results/
<environment>.json; failing captures and diffs: build/snapshot-failures/<environment>/. The Photos
timeline cold-start stages are a test case of their own, each shot labelled with its stage.

  scripts/screenshot-report.py               report on the goldens and results already on disk
  scripts/screenshot-report.py --run         run the tests on every platform (no build), then report
"""
import argparse
import datetime
import json
import os
import re
import struct
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_DIR = os.path.join(ROOT, "build")
OUT = os.path.join(OUT_DIR, "screenshot-report.html")
UI = os.path.join(ROOT, "tests", "ui")
MANIFEST = os.path.join(UI, "screens.json")
GOLDENS = os.path.join(UI, "goldens")
RESULTS = os.path.join(OUT_DIR, "snapshot-results")
APPS = [("photos", "Photos"), ("keep", "Drive")]
ENV = re.compile(r"(ios|macos|windows|web)-")


def png_size(path):
    with open(path, "rb") as f:
        head = f.read(24)
    if len(head) < 24 or head[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    return struct.unpack(">II", head[16:24])


def rel(path):
    return os.path.relpath(path, OUT_DIR)


def environments():
    """Every environment with goldens or results: {name: (platform, results or None)}."""
    found = {}
    for d in sorted(os.listdir(GOLDENS)) if os.path.isdir(GOLDENS) else []:
        if ENV.match(d) and os.path.isdir(os.path.join(GOLDENS, d)):
            found[d] = (d.split("-", 1)[0], None)
    for f in sorted(os.listdir(RESULTS)) if os.path.isdir(RESULTS) else []:
        if f.endswith(".json") and ENV.match(f):
            with open(os.path.join(RESULTS, f)) as fh:
                res = json.load(fh)
            found[f[:-5]] = (res.get("platform") or f.split("-", 1)[0], res)
    return found


def case(name, platform, specs, env, app, status):
    shots, errors = [], []
    for s in specs:
        golden = os.path.join(GOLDENS, env, f"{app}.{s['name']}.png")
        shot = {"name": s["name"], "failure": None, "args": s.get("args")}
        shot["file"] = rel(golden) if os.path.exists(golden) else None
        shot["size"] = png_size(golden) if shot["file"] else None
        shot["updated"] = datetime.datetime.fromtimestamp(os.path.getmtime(golden)).isoformat(timespec="minutes") if shot["file"] else None
        if s.get("stage"):
            shot["stage"] = s["stage"]
        res = status.get(s["name"])
        if res and res["result"] in ("failure", "error"):
            errors.append(f"{s['name']}: {(res.get('error') or res['result']).splitlines()[0]}")
            capture = res.get("capture") and os.path.join(ROOT, res["capture"])
            if capture and os.path.exists(capture):
                shot["failure"] = {"testImage": rel(capture)}
                if shot["file"]:
                    shot["failure"]["masterImage"] = shot["file"]
                diff = res.get("diff") and os.path.join(ROOT, res["diff"])
                if diff and os.path.exists(diff):
                    shot["failure"]["isolatedDiff"] = rel(diff)
        shots.append(shot)
    results = [status[s["name"]]["result"] for s in specs if s["name"] in status]
    result = None
    if results:
        result = "error" if "error" in results else "failure" if "failure" in results else "success"
    return {"platform": platform, "name": f"{name} · {env}", "shots": shots, "result": result, "error": "\n".join(errors)}


def build():
    with open(MANIFEST) as f:
        manifest = json.load(f)
    envs = environments()
    runs = [r["at"] for _, r in envs.values() if r and r.get("at")]
    data = {"generated": datetime.datetime.now().isoformat(timespec="seconds"), "run": max(runs) if runs else None, "apps": []}
    for app, title in APPS:
        spec = manifest["apps"].get(app, {})
        stages = spec.get("coldstart", {}).get("stages", [])
        cases, orphans = [], []
        for env, (platform, res) in envs.items():
            status = ((res or {}).get("apps") or {}).get(app, {})
            screens = spec.get(platform, [])
            mine = [s for s in stages if platform in s.get("platforms", [platform])]
            edir = os.path.join(GOLDENS, env)
            has = os.path.isdir(edir) and any(f.startswith(app + ".") for f in os.listdir(edir))
            if not (status or has):
                continue
            cases.append(case("screens", platform, screens, env, app, status))
            if mine:
                cases.append(case("timeline cold start", platform, mine, env, app, status))
            claimed = {f"{app}.{s['name']}.png" for s in screens + mine}
            for f in sorted(os.listdir(edir)) if os.path.isdir(edir) else []:
                if f.startswith(app + ".") and f.endswith(".png") and f not in claimed:
                    orphans.append({"platform": platform, "name": f[len(app) + 1:-4], "file": rel(os.path.join(edir, f)), "size": png_size(os.path.join(edir, f))})
        if cases or orphans:
            data["apps"].append({"id": app, "title": title, "testFile": rel(MANIFEST), "cases": cases, "orphans": orphans})
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--run", action="store_true", help="run the screenshot tests on every platform (apps already built) before reporting")
    parser.add_argument("--open", action="store_true", help="open the report in the default browser")
    args = parser.parse_args()
    if args.run:
        subprocess.run([os.path.join(UI, "snapshots.sh"), "all", "--no-build"])
    data = build()
    with open(os.path.join(ROOT, "scripts", "screenshot-report.html")) as f:
        template = f.read()
    os.makedirs(OUT_DIR, exist_ok=True)
    with open(OUT, "w") as f:
        f.write(template.replace("/*DATA*/null", json.dumps(data).replace("</", "<\\/")))
    print(OUT)
    if args.open:
        subprocess.run(["open", OUT])


if __name__ == "__main__":
    main()
