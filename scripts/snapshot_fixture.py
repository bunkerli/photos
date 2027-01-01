#!/usr/bin/env python3
"""The test fixture behind the screenshot tests (tests/ui/screenshots, features.md "Native
screenshot tests"): a seeded test server (scripts/test-server.sh, mock data only) behind a gating
proxy, and a control API the tests call over HTTP, so the same sequence drives every platform's app
(the platform's own driver cannot hold the app's requests).

The app signs in to the proxy (http://127.0.0.1:<port>). The proxy can hold the head requests
(`/vault/<id>/head`, `/heads`: the app has not heard from the server) or the downloads
(`/vault/<id>/blob/<hash>`, `/index/`: it knows the server's head and is taking it in), so a test
captures a stage while the request that proves the app reached it is held. Control, under
`/__fixture/`:
  POST fresh              a fresh seeded server (cloned from the cached seed), all gates open
  POST hold/<kind>        hold `head` or `data` requests from now on
  POST release/<kind>     let them through
  GET  mark/<kind>        {"n": requests of that kind held so far}
  GET  held/<kind>?since=n  waits until one more than `n` has been held (504 after 90 s)
  GET  idle               waits until no request for 2 s (504 after 300 s: on a first launch the
                          background jobs, such as the duplicates scan, read every photo)
  POST seed/<n>           commit `n` (1, 2, …) of 4 newer photos straight to the server

  scripts/snapshot_fixture.py [--port 5190] [--api-port 5182] [--photos 500] [-- command …]
With a command it runs it (BUNKERLI_FIXTURE in its environment) and stops everything after it.
"""
import argparse
import http.client
import http.server
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
import urllib.parse

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORK = os.path.join(ROOT, "build", "snapshot-fixture")
USER, PASSWORD = "demo", "demo-password-1"
HEAD = re.compile(r"^/vault/[^/]+/heads?(\?|$)")
DATA = re.compile(r"^/vault/[^/]+/(blob/(?!config|delete)|index/)")
HOP = {"connection", "keep-alive", "transfer-encoding", "proxy-connection", "upgrade", "te", "trailer", "content-length"}
DAY_MS = 86_400_000
BASE_NEWEST_MS = 1_760_000_000_000
PER_COMMIT = 4


def log(msg):
    print(f"fixture: {msg}", file=sys.stderr, flush=True)


class Server:
    """The seeded test server, restarted from the cached seed for each `fresh`."""

    def __init__(self, port, photos):
        self.port, self.photos, self.proc = port, photos, None

    def start(self):
        self.stop()
        env = dict(os.environ, API_PORT=str(self.port), PHOTOS=str(self.photos))
        self.log = open(os.path.join(WORK, "server.log"), "w")
        self.proc = subprocess.Popen([os.path.join(ROOT, "scripts", "test-server.sh")], env=env, stdout=self.log, stderr=subprocess.STDOUT,
                                     start_new_session=True)
        end = time.monotonic() + 900
        while time.monotonic() < end:
            if self.proc.poll() is not None:
                raise RuntimeError(f"the test server stopped (see {WORK}/server.log)")
            try:
                c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=2)
                c.request("GET", "/healthz")
                ok = c.getresponse().status == 200
                c.close()
                if ok and self.ready():
                    return
            except OSError:
                pass
            time.sleep(0.5)
        raise RuntimeError("the test server did not start")

    def ready(self):
        with open(os.path.join(WORK, "server.log")) as f:
            return "Server on " in f.read()[-4000:]

    def stop(self):
        if self.proc and self.proc.poll() is None:
            os.killpg(self.proc.pid, signal.SIGTERM)
            try:
                self.proc.wait(20)
            except subprocess.TimeoutExpired:
                os.killpg(self.proc.pid, signal.SIGKILL)
                self.proc.wait()
        self.proc = None


class Fixture:
    def __init__(self, port, api_port, photos):
        self.server = Server(api_port, photos)
        self.upstream = ("127.0.0.1", api_port)
        self.cond = threading.Condition()
        self.closed = set()
        self.held = {"head": 0, "data": 0}
        self.arrived = {"head": 0, "data": 0}
        self.inflight = 0
        self.last = time.monotonic()
        self.log = open(os.path.join(WORK, "proxy.log"), "a", buffering=1)
        fixture = self

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *a):
                pass

            def reply(self, status, body):
                data = json.dumps(body).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def control(self):
                length = int(self.headers.get("Content-Length") or 0)
                if length:
                    self.rfile.read(length)
                url = urllib.parse.urlparse(self.path)
                parts = url.path.split("/")[2:]
                query = urllib.parse.parse_qs(url.query)
                try:
                    status, body = fixture.command(parts, query)
                except Exception as e:
                    status, body = 500, {"error": str(e)}
                self.reply(status, body)

            def handle_one(self):
                if self.path.startswith("/__fixture/"):
                    return self.control()
                length = int(self.headers.get("Content-Length") or 0)
                body = self.rfile.read(length) if length else None
                if not length and self.headers.get("Transfer-Encoding", "").lower() == "chunked":
                    body = b""
                    while True:
                        size = int(self.rfile.readline().split(b";")[0], 16)
                        if size == 0:
                            self.rfile.readline()
                            break
                        body += self.rfile.read(size)
                        self.rfile.readline()
                kind = "head" if HEAD.match(self.path) else "data" if DATA.match(self.path) else None
                fixture.wait_gate(kind, f"{self.command} {self.path}")
                with fixture.cond:
                    fixture.inflight += 1
                try:
                    conn = http.client.HTTPConnection(*fixture.upstream, timeout=120)
                    headers = {k: v for k, v in self.headers.items() if k.lower() not in HOP}
                    conn.request(self.command, self.path, body=body, headers=headers)
                    r = conn.getresponse()
                    data = r.read()
                    conn.close()
                    self.send_response(r.status, r.reason)
                    for k, v in r.getheaders():
                        if k.lower() not in HOP:
                            self.send_header(k, v)
                    self.send_header("Content-Length", str(len(data)))
                    self.end_headers()
                    if self.command != "HEAD":
                        try:
                            self.wfile.write(data)
                        except (BrokenPipeError, ConnectionResetError):
                            self.close_connection = True
                    fixture.log.write(f"{time.strftime('%H:%M:%S')} {r.status} {self.command} {self.path[:120]}\n")
                finally:
                    with fixture.cond:
                        fixture.inflight -= 1
                        fixture.last = time.monotonic()
                        fixture.cond.notify_all()

            do_GET = do_POST = do_PUT = do_DELETE = do_PATCH = do_HEAD = handle_one

        class Threaded(http.server.ThreadingHTTPServer):
            def handle_error(self, request, client_address):
                pass

        self.http = Threaded(("127.0.0.1", port), Handler)
        self.http.daemon_threads = True
        self.url = f"http://127.0.0.1:{port}"

    def command(self, parts, query):
        what, arg = parts[0], parts[1] if len(parts) > 1 else None
        if what == "fresh":
            self.open_all()
            self.server.start()
            return 200, {"server": f"http://{self.upstream[0]}:{self.upstream[1]}"}
        if what in ("hold", "release", "mark", "held") and arg not in self.held:
            return 400, {"error": f"unknown kind {arg}"}
        if what == "hold":
            with self.cond:
                self.closed.add(arg)
            return 200, {}
        if what == "release":
            with self.cond:
                self.closed.discard(arg)
                self.cond.notify_all()
            return 200, {}
        if what == "mark":
            with self.cond:
                return 200, {"n": self.arrived[arg]}
        if what == "held":
            since = int(query.get("since", ["0"])[0])
            with self.cond:
                if not self.cond.wait_for(lambda: self.arrived[arg] > since, 90):
                    return 504, {"error": f"the app never asked for {'the head' if arg == 'head' else 'a download'} within 90 s"}
            return 200, {}
        if what == "idle":
            return self.wait_idle()
        if what == "seed":
            self.seed(int(arg))
            return 200, {}
        return 404, {"error": f"unknown command {what}"}

    def wait_gate(self, kind, what):
        with self.cond:
            if kind not in self.closed:
                return
            self.held[kind] += 1
            self.arrived[kind] += 1
            self.log.write(f"{time.strftime('%H:%M:%S')} held {what[:120]}\n")
            self.cond.notify_all()
            self.cond.wait_for(lambda: kind not in self.closed)
            self.held[kind] -= 1

    def wait_idle(self, quiet=2.0, timeout=300):
        end = time.monotonic() + timeout
        with self.cond:
            while True:
                idle_for = time.monotonic() - self.last
                if self.inflight == 0 and idle_for >= quiet:
                    return 200, {}
                if time.monotonic() > end:
                    return 504, {"error": f"the app kept the network busy for {timeout} s ({self.inflight} open, {sum(self.held.values())} held)"}
                self.cond.wait(quiet - idle_for if self.inflight == 0 else 1)

    def open_all(self):
        with self.cond:
            self.closed.clear()
            self.cond.notify_all()

    def seed(self, commit):
        exe = os.path.join(ROOT, "core", "target", "release", "bunkerli_seed")
        server = f"http://{self.upstream[0]}:{self.upstream[1]}"
        d = os.path.join(WORK, f"seed-{commit}")
        shutil.rmtree(d, ignore_errors=True)
        r = subprocess.run([exe, server, USER, PASSWORD, str(PER_COMMIT), d, "--located", "--newest", str(BASE_NEWEST_MS + commit * DAY_MS),
                            "--first", str(500 + PER_COMMIT * commit)], capture_output=True, text=True)
        if r.returncode:
            raise RuntimeError(f"seeding commit {commit} failed: {(r.stderr or r.stdout).strip()[-300:]}")

    def serve(self):
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def close(self):
        self.open_all()
        self.http.shutdown()
        self.server.stop()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--port", type=int, default=int(os.environ.get("FIXTURE_PORT", "5190")))
    parser.add_argument("--api-port", type=int, default=int(os.environ.get("API_PORT", "5182")))
    parser.add_argument("--photos", type=int, default=int(os.environ.get("PHOTOS", "500")))
    parser.add_argument("command", nargs=argparse.REMAINDER)
    opts = parser.parse_args()
    command = opts.command[1:] if opts.command[:1] == ["--"] else opts.command
    os.makedirs(WORK, exist_ok=True)
    subprocess.run(["cargo", "build", "-q", "--release", "-p", "bunkerli-photos", "--bin", "bunkerli_seed"], cwd=os.path.join(ROOT, "core"), check=True)
    fixture = Fixture(opts.port, opts.api_port, opts.photos)
    fixture.serve()
    log(f"control and proxy on {fixture.url}")
    stop = threading.Event()
    signal.signal(signal.SIGTERM, lambda *_: stop.set())
    try:
        if command:
            return subprocess.run(command, env=dict(os.environ, BUNKERLI_FIXTURE=fixture.url)).returncode
        while not stop.wait(1):
            pass
        return 0
    except KeyboardInterrupt:
        return 130
    finally:
        fixture.close()


if __name__ == "__main__":
    sys.exit(main())
