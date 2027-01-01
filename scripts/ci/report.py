#!/usr/bin/env python3
"""The CI report (features.md "CI report"): one run of .github/workflows/ci.yml grouped by category,
from the run's jobs and steps (the Actions API), every Rust test in the cargo test logs the test
jobs upload, the coverage table, and every screenshot test, with the golden, capture and diff of
each one that failed and the golden of each one that matched it. Writes <out>/summary.md (the run's job summary), <out>/comment.json (the pull
request comment, under GitHub's size limit) and <out>/images/ (those screenshots, which the
workflow publishes at --image-base; without it the report links them relative to <out>).

  scripts/ci/report.py --jobs jobs.jsonl --artifacts <dir> --out <dir> [--image-base URL] [--run-url URL] [--sha SHA]
"""
import argparse
import json
import os
import re
import shutil
import urllib.parse
from datetime import datetime

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MARKER = "<!-- bunkerli-ci-report -->"


def coverage_floor():
    try:
        with open(os.path.join(ROOT, "core", "coverage-floor")) as f:
            return f.read().strip()
    except OSError:
        return "?"
COMMENT_LIMIT = 60_000
SUMMARY_LIMIT = 900_000

CATEGORIES = [
    dict(title="Checks", job="Checks", checks=["Secrets", "Third-party notices are current", "Licences, bans and advisories"]),
    dict(title="Wire classes", job="Wire classes", checks=["Requests are built only from Wire values", "Every field has a class, and the manifest is current"]),
    dict(title="Rust core", job="Rust core", main="Tests", log="rust.log", meta="rust-metadata.json", workspace="core"),
    dict(title="Coverage and live tests", job="Coverage", main="Rust core line coverage", log="coverage.log", meta="coverage-metadata.json", workspace="core", coverage=True),
    dict(title="Server", job="Server", main="Tests", log="server.log", meta="server-metadata.json", workspace="backend/bunkerli-server"),
    dict(title="Self-hosting", job="Self-hosting", checks=["Smoke test"]),
    dict(title="Apple builds", job="Apple build", checks=["Rust core for macOS and the iOS simulator", "Bunkerli Photos for macOS", "Swift logic tests", "Bunkerli Photos for the iOS simulator", "Drive's Rust core for macOS and the iOS simulator", "Bunkerli Drive for macOS", "Bunkerli Drive for the iOS simulator"]),
    dict(title="Screenshots", job="Screenshots", main="Screenshot tests", screenshots="snapshot-results"),
    dict(title="Flutter screenshots", job="Flutter screenshots (Linux)", main="Screenshot tests", screenshots="flutter-snapshot-results"),
    dict(title="End-to-end", job="End-to-end", main="End-to-end tests", junit=["e2e.xml", "e2e-keep.xml"]),
]
SETUP_STEPS = ("Set up job", "Complete job", "Post ")
ICON = {"passed": "✅", "failed": "❌", "skipped": "⏭️", "cancelled": "⚠️", "not run": "➖"}

ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")
RUNNING = re.compile(r"^\s*Running (unittests )?(\S+) \((\S+)\)\s*$")
DOCTESTS = re.compile(r"^\s*Doc-tests (\S+)\s*$")
TEST = re.compile(r"^test (.+?) \.\.\. (ok|FAILED|ignored(?:, (.*))?)\s*$")
STARTED = re.compile(r"^test (\S+) \.\.\. ")
RESULT = re.compile(r"^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;")
OUTPUT = re.compile(r"^---- (.+?) (?:stdout|stderr) ----$")
BUILD_ERROR = re.compile(r"^error(\[E\d+\])?: ")
MISSING = re.compile(r"^(/\S+\.rs): ([\d, -]+)$")


def find(base, name):
    for d, _, files in os.walk(base):
        if name in files:
            return os.path.join(d, name)
    return None


def read_lines(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return [ANSI.sub("", l.rstrip("\n").rstrip("\r")) for l in f]


# --- Rust: cargo test / cargo llvm-cov logs ------------------------------------------------------

def load_targets(meta_path, workspace):
    if not meta_path:
        return {}
    with open(meta_path) as f:
        meta = json.load(f)
    targets = {}
    for p in meta["packages"]:
        pkg_dir = os.path.dirname(p["manifest_path"])
        for t in p["targets"]:
            targets.setdefault(t["name"].replace("-", "_"), []).append(dict(
                package=p["name"], kinds=t["kind"], rel=os.path.relpath(t["src_path"], pkg_dir),
                path=os.path.join(workspace, os.path.relpath(t["src_path"], meta["workspace_root"]))))
    return targets


def defines(target, names):
    """How many of the test functions `names` the target's source (and its module folder) define."""
    src = os.path.join(ROOT, target["path"])
    files = [src] if os.path.isfile(src) else []
    folder = os.path.splitext(src)[0]
    for d, _, fs in os.walk(folder):
        files += [os.path.join(d, f) for f in fs if f.endswith(".rs")]
    text = ""
    for f in files:
        with open(f, encoding="utf-8", errors="replace") as fh:
            text += fh.read()
    return sum(1 for n in names if re.search(rf"\bfn {re.escape(n.split('::')[-1])}\s*[<(]", text))


def identify(group, targets):
    """The package and a label for a test binary, from the cargo metadata the job uploaded; two
    targets of one name in different packages are told apart by which defines the tests run."""
    if group["doc"]:
        found = [t for t in targets.get(group["binary"], []) if set(t["kinds"]) & {"lib", "rlib", "staticlib", "cdylib", "proc-macro"}]
        label = "doc tests"
    else:
        found = [t for t in targets.get(group["binary"], []) if t["rel"] == group["src"]]
        label = "unit tests" if group["unit"] else group["src"]
    packages = sorted({t["package"] for t in found})
    if len(packages) > 1:
        names = [t["name"] for t in group["tests"]]
        scored = sorted(((defines(t, names), t["package"]) for t in found), reverse=True)
        if scored[0][0] > 0 and scored[0][0] > scored[1][0]:
            packages = [scored[0][1]]
    group["package"] = " or ".join(packages) if packages else group["binary"]
    group["label"] = label


def parse_libtest(lines, targets):
    """Groups (one per test binary) of tests, each passed, failed or skipped, with the output of
    the failed ones; a binary that never printed its result line crashed. Also the build error,
    when nothing ran."""
    groups, g = [], None

    def close():
        if g is None:
            return
        failed_names = set(g["failures"])
        for t in g["tests"]:
            if t["status"] is None:
                t["status"] = "failed" if t["name"] in failed_names or not g["done"] else "passed"
                if not g["done"] and t["name"] not in failed_names:
                    t["detail"] = "did not finish: the test binary stopped while it ran"
            if t["status"] == "failed" and t["name"] in g["output"]:
                t["detail"] = "\n".join(g["output"][t["name"]]).strip()
        if not g["done"]:
            tail = "\n".join(g["raw"][-40:]).strip()
            g["tests"].append(dict(name="(the test binary did not finish)", status="failed", detail=tail))
        else:
            passed, failed, ignored = g["counts"]
            have = {s: sum(1 for t in g["tests"] if t["status"] == s) for s in ("passed", "failed", "skipped")}
            g["unlisted"] = dict(passed=max(0, passed - have["passed"]), failed=max(0, failed - have["failed"]), skipped=max(0, ignored - have["skipped"]))
        identify(g, targets)
        groups.append(g)

    def start(**kw):
        return dict(tests=[], index={}, failures=[], output={}, raw=[], done=False, counts=None,
                    unlisted=dict(passed=0, failed=0, skipped=0), mode=None, current=None, **kw)

    for line in lines:
        m = RUNNING.match(line)
        d = DOCTESTS.match(line)
        if m or d:
            close()
            if m:
                g = start(unit=bool(m.group(1)), src=m.group(2), binary=os.path.basename(m.group(3)).rsplit("-", 1)[0], doc=False)
            else:
                g = start(unit=False, src="", binary=d.group(1).replace("-", "_"), doc=True)
            continue
        if g is None:
            continue
        g["raw"].append(line)
        r = RESULT.match(line)
        if r:
            g["done"] = True
            g["counts"] = tuple(int(x) for x in r.groups())
            g["mode"] = None
            continue
        if line == "failures:":
            g["mode"] = "names" if g["mode"] == "output" else "output"
            g["current"] = None
            continue
        if g["mode"] == "output":
            o = OUTPUT.match(line)
            if o:
                g["current"] = o.group(1)
                g["output"].setdefault(g["current"], [])
            elif g["current"]:
                g["output"][g["current"]].append(line)
            continue
        if g["mode"] == "names":
            if line.startswith("    ") and line.strip():
                g["failures"].append(line.strip())
            continue
        t = TEST.match(line)
        if t:
            name, status = t.group(1), t.group(2)
            entry = g["index"].get(name)
            if entry is None:
                entry = dict(name=name, status=None, detail=None)
                g["index"][name] = entry
                g["tests"].append(entry)
            entry["status"] = "passed" if status == "ok" else "failed" if status == "FAILED" else "skipped"
            if entry["status"] == "skipped" and t.group(3):
                entry["detail"] = t.group(3)
            continue
        s = STARTED.match(line)
        if s and s.group(1) not in g["index"]:
            entry = dict(name=s.group(1), status=None, detail=None)
            g["index"][s.group(1)] = entry
            g["tests"].append(entry)
    close()

    build_error = None
    if not groups:
        for i, line in enumerate(lines):
            if BUILD_ERROR.match(line):
                build_error = "\n".join(lines[i:i + 60]).strip()
                break
    return groups, build_error


def parse_coverage(lines):
    rows, total, missing = [], None, {}
    in_missing = False
    for line in lines:
        if line.startswith("Uncovered Lines:"):
            in_missing = True
            continue
        if in_missing:
            m = MISSING.match(line)
            if m:
                missing[m.group(1)] = m.group(2)
                continue
            if not line.strip():
                continue
            in_missing = False
        p = line.split()
        if (len(p) >= 10 and (p[0].endswith(".rs") or p[0] == "TOTAL") and p[7].isdigit() and p[8].isdigit()
                and (p[9].endswith("%") or p[9] == "-")):
            row = dict(file=p[0], lines=int(p[7]), missed=int(p[8]), cover=p[9])
            if p[0] == "TOTAL":
                total = row
            else:
                rows.append(row)
    for row in rows:
        row["uncovered"] = next((v for k, v in missing.items() if k.endswith("/" + row["file"])), "")
    return total, rows


# --- Screenshots ----------------------------------------------------------------------------------

def stage_labels():
    try:
        with open(os.path.join(ROOT, "tests", "ui", "screens.json")) as f:
            manifest = json.load(f)
    except OSError:
        return {}
    labels = {}
    for app, spec in manifest.get("apps", {}).items():
        for s in spec.get("coldstart", {}).get("stages", []):
            labels[(app, s["name"])] = s["stage"]
    return labels


def parse_screenshots(artifacts, out, image_base, flutter):
    """The screenshot results, of the Flutter app's environments or of the native apps'."""
    labels = stage_labels()

    def publish(env, label, shot, src):
        if not (src and os.path.isfile(src)):
            return None
        rel = os.path.join("images", env, label.lower(), shot)
        os.makedirs(os.path.dirname(os.path.join(out, rel)), exist_ok=True)
        shutil.copyfile(src, os.path.join(out, rel))
        return f"{image_base.rstrip('/')}/{urllib.parse.quote(rel[len('images/'):])}?raw=true" if image_base else rel

    groups = []
    for d, _, files in sorted(os.walk(artifacts)):
        if os.path.basename(d) != "snapshot-results" or os.path.basename(os.path.dirname(d)) != "build":
            continue
        root = os.path.dirname(os.path.dirname(d))
        for name in sorted(files):
            if not name.endswith(".json"):
                continue
            with open(os.path.join(d, name)) as f:
                data = json.load(f)
            env = data.get("environment", name[:-5])
            if env.startswith("flutter-") != flutter:
                continue
            screens = dict(name=f"{env} · screens", tests=[], unlisted=dict(passed=0, failed=0, skipped=0))
            cold = dict(name=f"{env} · cold start", tests=[], unlisted=dict(passed=0, failed=0, skipped=0))
            for app, shots in sorted(data.get("apps", {}).items()):
                for shot, entry in sorted(shots.items()):
                    result = entry.get("result")
                    test = dict(name=f"{app} · {shot}", stage=labels.get((app, shot)), detail=entry.get("error"), images=[])
                    file = f"{app}.{shot}.png"
                    golden = os.path.join(root, "tests", "ui", "goldens", env, file)
                    if not os.path.isfile(golden):
                        golden = os.path.join(ROOT, "tests", "ui", "goldens", env, file)
                    if result == "success":
                        test["status"] = "passed"
                        test["shown"] = publish(env, "golden", file, golden)
                    elif result == "recorded":
                        test["status"], test["detail"] = "skipped", "recorded as the golden"
                    else:
                        test["status"] = "failed"
                        sources = [("Golden", golden),
                                   ("Capture", os.path.join(root, entry["capture"]) if entry.get("capture") else None),
                                   ("Diff", os.path.join(root, entry["diff"]) if entry.get("diff") else None)]
                        test["images"] = [(label, publish(env, label, file, src)) for label, src in sources]
                    (cold if shot.startswith("cold_") else screens)["tests"].append(test)
            groups += [g for g in (screens, cold) if g["tests"]]
    return groups


# --- End-to-end (node:test JUnit) -----------------------------------------------------------------

def parse_junit(path):
    import xml.etree.ElementTree as ET
    groups = {}
    for case in ET.parse(path).getroot().iter("testcase"):
        name = os.path.basename(case.get("file") or "") or case.get("classname") or "tests"
        name = re.sub(r"\.test\.mjs$", "", name)
        g = groups.setdefault(name, dict(name=name, tests=[], unlisted=dict(passed=0, failed=0, skipped=0)))
        failure = case.find("failure")
        if failure is not None:
            g["tests"].append(dict(name=case.get("name"), status="failed", detail=fence(failure.get("message") or (failure.text or "").strip())))
        elif case.find("skipped") is not None:
            g["tests"].append(dict(name=case.get("name"), status="skipped", detail=None))
        else:
            g["tests"].append(dict(name=case.get("name"), status="passed", detail=None))
    return list(groups.values())


# --- Jobs ------------------------------------------------------------------------------------------

def load_jobs(path):
    jobs = {}
    if path and os.path.isfile(path):
        with open(path) as f:
            for line in f:
                if line.strip():
                    job = json.loads(line)
                    jobs[job["name"]] = job
    return jobs


def duration(job):
    try:
        a = datetime.fromisoformat(job["started_at"].replace("Z", "+00:00"))
        b = datetime.fromisoformat(job["completed_at"].replace("Z", "+00:00"))
    except (KeyError, TypeError, AttributeError, ValueError):
        return ""
    s = max(0, int((b - a).total_seconds()))
    return f"{s // 60}m {s % 60:02d}s" if s >= 60 else f"{s}s"


def step_link(job, step):
    return f"{job['html_url']}#step:{step['number']}:1" if job.get("html_url") else None


def build_category(cat, jobs, artifacts, out, image_base):
    job = jobs.get(cat["job"])
    c = dict(title=cat["title"], job=job, groups=[], notes=[], coverage=None, status=None, screenshots=cat.get("screenshots"))
    steps = (job or {}).get("steps") or []
    if job:
        if "checks" in cat:
            tests = []
            for s in steps:
                if s["name"] in cat["checks"]:
                    status = {"success": "passed", "failure": "failed"}.get(s.get("conclusion"), "skipped")
                    link = step_link(job, s)
                    tests.append(dict(name=s["name"], status=status, detail=f"[step log]({link})" if status == "failed" and link else None, link=True))
            if tests:
                c["groups"].append(dict(name=cat["title"], tests=tests, unlisted=dict(passed=0, failed=0, skipped=0)))
    if cat.get("log"):
        own = os.path.join(artifacts, "ci-" + cat["log"].removesuffix(".log"))
        log = find(own, cat["log"])
        if log:
            lines = read_lines(log)
            groups, build_error = parse_libtest(lines, load_targets(find(own, cat["meta"]), cat["workspace"]))
            for g in groups:
                g["name"] = f"{g['package']} › {g['label']}"
            c["groups"] += groups
            if build_error:
                c["notes"].append("Did not build:\n\n" + fence(build_error))
            elif not groups:
                c["no_results"] = True
                c["notes"].append("The log has no test results: the tests did not run.")
            if cat.get("coverage"):
                c["coverage"] = parse_coverage(lines)
    if cat.get("screenshots"):
        c["groups"] += parse_screenshots(artifacts, out, image_base, cat["title"].startswith("Flutter"))
    if cat.get("junit"):
        reports = [r for r in (find(artifacts, name) for name in cat["junit"]) if r]
        for report in reports:
            c["groups"] += parse_junit(report)
        if not reports and job and job.get("conclusion") not in ("skipped", None):
            c["no_results"] = True
            c["notes"].append("There are no test results: the tests did not run.")
    counts = totals(c["groups"])
    for s in steps:
        if (s.get("conclusion") == "failure" and s["name"] not in cat.get("checks", []) and not s["name"].startswith(SETUP_STEPS)
                and not (s["name"] == cat.get("main") and counts["failed"])):
            link = step_link(job, s)
            c["notes"].append(f"Failed at step **{s['name']}**" + (f" ([log]({link}))" if link else ""))
    conclusion = (job or {}).get("conclusion")
    if conclusion == "skipped":
        c["status"] = "skipped"
        c["notes"].insert(0, "Not run: nothing it covers changed.")
    elif conclusion == "cancelled":
        c["status"] = "cancelled"
    elif conclusion == "failure" or counts["failed"] or c.get("no_results"):
        c["status"] = "failed"
        if not counts["failed"] and not c["notes"]:
            c["notes"].append("The job failed" + (f" ([log]({job['html_url']}))" if job and job.get("html_url") else "") + ".")
    elif conclusion == "success" or counts["passed"]:
        c["status"] = "passed"
    else:
        c["status"] = "not run"
    return c


def totals(groups):
    n = dict(passed=0, failed=0, skipped=0)
    for g in groups:
        for t in g["tests"]:
            n[t["status"]] += 1
        for k, v in g.get("unlisted", {}).items():
            n[k] += v
    return n


# --- Markdown ----------------------------------------------------------------------------------------

def fence(text, lang="text"):
    ticks = max([3] + [len(m) + 1 for m in re.findall(r"`{3,}", text)])
    return f"{'`' * ticks}{lang}\n{text}\n{'`' * ticks}"


def clip(text, limit):
    if limit is None or len(text) <= limit:
        return text
    head = limit // 3
    return text[:head] + "\n… (cut; the full output is in the job log) …\n" + text[-(limit - head):]


def cell(text):
    return str(text).replace("|", "\\|").replace("\n", " ")


def count_line(n):
    parts = [f"{n['passed']:,} passed"]
    if n["failed"]:
        parts.append(f"{n['failed']:,} failed")
    if n["skipped"]:
        parts.append(f"{n['skipped']:,} skipped")
    return " · ".join(parts)


def render_gallery(tests):
    """The goldens of the screens that matched them, three to a row."""
    lines = ["| | | |", "|---|---|---|"]
    for i in range(0, len(tests), 3):
        row = [f'{cell(t["name"].split(" · ")[-1])}<br><img src="{t["shown"]}" width="260">' for t in tests[i:i + 3]]
        lines.append("| " + " | ".join(row + [""] * (3 - len(row))) + " |")
    return lines


def render_failure(screenshots, g, t, level):
    output_limit, show_images = [(4000, True), (1200, True), (0, True), (0, False)][level]
    title = f"`{g['name']} › {t['name']}`" if not screenshots else f"`{g['name']}` **{t['name']}**"
    lines = [f"- {title}" + (f" — {t['stage']}" if t.get("stage") else "")]
    if t.get("detail") and t.get("link"):
        lines[0] += f" ({t['detail']})"
    elif t.get("detail") and t.get("images") is not None:
        lines[0] += f": {cell(t['detail'])}"
    elif t.get("detail") and output_limit:
        body = clip(t["detail"], output_limit)
        lines += ["", "  <details><summary>output</summary>", "", "\n".join("  " + l for l in fence(body).split("\n")), "", "  </details>"]
    if t.get("images") and show_images:
        heads = [label for label, _ in t["images"]]
        imgs = [f'<img src="{url}" width="260">' if url else "—" for _, url in t["images"]]
        lines += ["", "  | " + " | ".join(heads) + " |", "  |" + "---|" * len(heads), "  | " + " | ".join(imgs) + " |"]
    return "\n".join(lines)


def render_category(c, level, full):
    n = totals(c["groups"])
    shown = [t for g in c["groups"] for t in g["tests"] if t.get("shown")] if level < 2 else []
    head = f"{ICON[c['status']]} {c['title']}"
    lines = [f"<details{' open' if c['status'] == 'failed' or shown else ''}><summary><b>{head}</b> · {count_line(n)}</summary>", ""]
    for note in c["notes"]:
        lines += [note, ""]
    if c["coverage"]:
        total, rows = c["coverage"]
        if total:
            lines.append(f"Line coverage **{total['cover']}** ({total['lines']:,} lines, {total['missed']:,} not covered; the gate is {coverage_floor()}%).")
            under = [r for r in rows if r["missed"]]
            if under:
                lines += ["", "| File | Lines | Not covered | Cover | Uncovered lines |", "|---|---:|---:|---:|---|"]
                for r in under[: (200 if full else 30)]:
                    lines.append(f"| `{r['file']}` | {r['lines']} | {r['missed']} | {r['cover']} | {cell(r['uncovered'][:200] or '—')} |")
                if len(under) > (200 if full else 30):
                    lines.append(f"\n{len(under) - 30} more files below 100%.")
            lines.append("")
        else:
            lines += ["No coverage table: the instrumented test run did not finish.", ""]
    groups = c["groups"]
    if groups and c["title"] not in ("Checks", "Apple builds") and level < 3:
        by_package = not c["screenshots"] and not full
        rows = {}
        for g in groups:
            key = g.get("package", g["name"]) if by_package else g["name"]
            r = rows.setdefault(key, dict(passed=0, failed=0, skipped=0))
            for k, v in totals([g]).items():
                r[k] += v
        label = "Crate" if by_package else "Group"
        lines += [f"| | {label} | Passed | Failed | Skipped |", "|---|---|---:|---:|---:|"]
        for key, r in rows.items():
            if not any(r.values()):
                continue
            icon = ICON["failed"] if r["failed"] else ICON["passed"] if r["passed"] else ICON["skipped"]
            lines.append(f"| {icon} | {cell(key)} | {r['passed']} | {r['failed']} | {r['skipped']} |")
        lines.append("")
    elif groups and level < 3:
        lines += ["| | Step |", "|---|---|"]
        for g in groups:
            for t in g["tests"]:
                lines.append(f"| {ICON[t['status']]} | {cell(t['name'])}{' · ' + t['detail'] if t.get('detail') else ''} |")
        lines.append("")
    if c["screenshots"] and groups and level < 2:
        for g in groups:
            lines += [f"<details><summary>{cell(g['name'])} · {count_line(totals([g]))}</summary>", "", "| | Screen | |", "|---|---|---|"]
            for t in g["tests"]:
                lines.append(f"| {ICON[t['status']]} | {cell(t['name'])} | {cell(t.get('stage') or t.get('detail') or '')} |")
            lines += ["", "</details>", ""]
    failures = [(g, t) for g in groups for t in g["tests"] if t["status"] == "failed"]
    if failures and c["title"] not in ("Checks", "Apple builds"):
        cap = [None, 30, 15, 10, 5][level + 1 if not full else 0]
        lines.append(f"**Failures** ({len(failures)})")
        lines.append("")
        for g, t in failures[:cap]:
            lines.append(render_failure(c["screenshots"], g, t, level))
        if cap and len(failures) > cap:
            lines.append(f"- … and {len(failures) - cap} more in the run's summary.")
        lines.append("")
    if shown:
        lines += [f"**The references of the {len(shown)} screens that matched them**", ""] + render_gallery(shown) + [""]
    if c["screenshots"] and groups:
        lines += [f"Every golden, and the capture and diff of each failed screen: `screenshot-report.html` in the run's `{c['screenshots']}` artifact.", ""]
    lines += ["</details>", ""]
    return "\n".join(lines)


def render(cats, run_url, sha, level, full):
    n = totals([g for c in cats for g in c["groups"]])
    failed = [c for c in cats if c["status"] == "failed"]
    if failed:
        title = f"❌ CI failed: {', '.join(c['title'] for c in failed)}"
    elif any(c["status"] == "cancelled" for c in cats):
        title = "⚠️ CI cancelled"
    else:
        title = "✅ CI passed"
    meta = [count_line(n)]
    if sha:
        meta.append(f"`{sha[:10]}`")
    if run_url:
        meta.append(f"[run]({run_url})")
    lines = [MARKER, f"## {title}", "", " · ".join(meta), "",
             "| | Category | Passed | Failed | Skipped | Time |", "|---|---|---:|---:|---:|---:|"]
    for c in cats:
        k = totals(c["groups"])
        name = f"[{c['title']}]({c['job']['html_url']})" if c["job"] and c["job"].get("html_url") else c["title"]
        lines.append(f"| {ICON[c['status']]} | {name} | {k['passed']:,} | {k['failed']:,} | {k['skipped']:,} | {duration(c['job'] or {})} |")
    lines.append("")
    for c in cats:
        lines.append(render_category(c, level, full))
    return "\n".join(lines)


def fit(cats, run_url, sha, limit, full):
    for level in range(4):
        text = render(cats, run_url, sha, level, full)
        if len(text) <= limit:
            return text
    cut = "\n\n… (cut to fit; the run's summary has the rest)\n"
    return text[: limit - len(cut)] + cut


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs")
    ap.add_argument("--artifacts", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--image-base")
    ap.add_argument("--run-url")
    ap.add_argument("--sha")
    a = ap.parse_args()
    shutil.rmtree(a.out, ignore_errors=True)
    os.makedirs(a.out)
    jobs = load_jobs(a.jobs)
    cats = [build_category(cat, jobs, a.artifacts, a.out, a.image_base) for cat in CATEGORIES]
    with open(os.path.join(a.out, "summary.md"), "w") as f:
        f.write(fit(cats, a.run_url, a.sha, SUMMARY_LIMIT, True))
    comment = fit(cats, a.run_url, a.sha, COMMENT_LIMIT, False)
    with open(os.path.join(a.out, "comment.md"), "w") as f:
        f.write(comment)
    with open(os.path.join(a.out, "comment.json"), "w") as f:
        json.dump({"body": comment}, f)
    failed = sum(totals(c["groups"])["failed"] for c in cats)
    print(f"report: {len(cats)} categories, {failed} failed tests, {os.path.join(a.out, 'summary.md')}")


if __name__ == "__main__":
    main()
