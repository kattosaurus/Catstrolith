#!/usr/bin/env python3
"""Catstrolith CurseForge API proxy.

Keeps CURSEFORGE_API_KEY on the server, allowlists the CurseForge endpoints the
launcher needs, rate-limits by client IP, and rewrites mod download URLs to
short-lived signed proxy links so the key never reaches clients.
"""

import base64
import hashlib
import hmac
import json
import os
import re
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

BASE_DIR = os.path.dirname(os.path.abspath(__file__))
ENV_FILE = os.environ.get("CATSTROLITH_PROXY_ENV", os.path.join(BASE_DIR, "curseforge.env"))
HOST = os.environ.get("CATSTROLITH_PROXY_HOST", "127.0.0.1")
PORT = int(os.environ.get("CATSTROLITH_PROXY_PORT", "8790"))
PUBLIC_BASE = os.environ.get(
    "CATSTROLITH_PROXY_PUBLIC",
    "https://catstrolith.kattosaur.us/api/curseforge",
)
UPSTREAM_API = "https://api.curseforge.com"
MAX_DOWNLOAD_BYTES = 64 * 1024 * 1024

MOD_ID = re.compile(r"^[1-9][0-9]{0,17}$")
CDN_HOST = re.compile(r"^(?:[a-z0-9-]+\.)*forgecdn\.net$")

LISTENERS = {
    "/v1/mods/search": {"burst": 20, "window": 10, "minute": 120},
    "/v1/mods/info": {"burst": 20, "window": 10, "minute": 120},
    "/v1/mods/files": {"burst": 20, "window": 10, "minute": 120},
    "/download": {"burst": 10, "window": 10, "minute": 60},
    "default": {"burst": 20, "window": 10, "minute": 120},
}

SEARCH_PARAMS = {
    "gameId": "432",
    "classId": "6",
}
ALLOWED_SEARCH = {
    "searchFilter", "gameVersion", "modLoaderType", "sortField",
    "sortOrder", "pageSize", "index", "categoryId", "gameVersionTypeId",
}
ALLOWED_FILES = {
    "gameVersion", "modLoaderType", "pageSize", "index", "gameVersionTypeId",
    "fileId", "fileStatus", "fileTypeId", "sortField", "sortOrder",
}


def load_api_key():
    key = os.environ.get("CURSEFORGE_API_KEY", "").strip()
    if key:
        return key.strip("\"'").strip()
    try:
        with open(ENV_FILE, "r", encoding="utf-8") as handle:
            for line in handle:
                name, sep, value = line.strip().partition("=")
                if sep and name.strip() == "CURSEFORGE_API_KEY":
                    return value.strip().strip("\"'").strip()
    except OSError:
        pass
    return ""


API_KEY = load_api_key()
if not API_KEY:
    sys.exit(f"FATAL: CURSEFORGE_API_KEY not found (expected in {ENV_FILE})")
SIGNING_KEY = hashlib.sha256(
    API_KEY.encode() + b"|catstrolith-curseforge-proxy-v1"
).digest()


def log(message):
    print(f"[{time.strftime('%Y-%m-%d %H:%M:%S')}] {message}", flush=True)


class SlidingLimiter:
    def __init__(self):
        self.lock = threading.Lock()
        self.hits = {}

    def check(self, client, limits):
        now = time.monotonic()
        with self.lock:
            hits = self.hits.get(client, [])
            hits = [t for t in hits if now - t < 60]
            recent = sum(1 for t in hits if now - t < limits["window"])
            if recent >= limits["burst"]:
                retry = int(limits["window"] - (now - next(t for t in hits if now - t < limits["window"]))) + 1
                self.hits[client] = hits
                return False, max(1, retry)
            if len(hits) >= limits["minute"]:
                retry = int(60 - (now - hits[0])) + 1
                self.hits[client] = hits
                return False, max(1, retry)
            hits.append(now)
            self.hits[client] = hits
            if len(self.hits) > 5000:
                cutoff = now - 60
                self.hits = {ip: ts for ip, ts in self.hits.items() if ts and ts[-1] > cutoff}
            return True, 0


LIMITER = SlidingLimiter()
CACHE = {}
CACHE_LOCK = threading.Lock()
CACHE_TTL = 60
CACHE_MAX = 300
CACHE_MAX_BODY = 2 * 1024 * 1024


def cache_get(key):
    now = time.monotonic()
    with CACHE_LOCK:
        entry = CACHE.get(key)
        if entry and entry[0] > now:
            return entry[1], entry[2]
        if entry:
            del CACHE[key]
    return None


def cache_put(key, status, body):
    if status != 200 or len(body) > CACHE_MAX_BODY:
        return
    now = time.monotonic()
    with CACHE_LOCK:
        if len(CACHE) >= CACHE_MAX:
            cutoff = now
            for old_key in [k for k, v in CACHE.items() if v[0] <= cutoff]:
                del CACHE[old_key]
            while len(CACHE) >= CACHE_MAX:
                del CACHE[next(iter(CACHE))]
        CACHE[key] = (now + CACHE_TTL, status, body)


def b64url(data):
    return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")


def sign_download(url, ttl=900):
    payload = f"{int(time.time()) + ttl}|{url}".encode("utf-8")
    sig = hmac.new(SIGNING_KEY, payload, hashlib.sha256).digest()[:16]
    return b64url(payload) + "." + b64url(sig)


def verify_download(token):
    try:
        encoded, sig = token.split(".", 1)
        payload = base64.urlsafe_b64decode(encoded + "=" * (-len(encoded) % 4))
        expected = hmac.new(SIGNING_KEY, payload, hashlib.sha256).digest()[:16]
        actual = base64.urlsafe_b64decode(sig + "=" * (-len(sig) % 4))
        if not hmac.compare_digest(expected, actual):
            return None
        exp_text, url = payload.decode("utf-8").split("|", 1)
        if int(exp_text) < int(time.time()):
            return None
        parsed = urllib.parse.urlsplit(url)
        if parsed.scheme != "https" or not CDN_HOST.fullmatch(parsed.hostname or ""):
            return None
        return url
    except (ValueError, UnicodeDecodeError, TypeError):
        return None


def valid_cdn_url(url):
    parsed = urllib.parse.urlsplit(url)
    return parsed.scheme == "https" and bool(CDN_HOST.fullmatch(parsed.hostname or ""))


def parse_query(params, allowed, forced=None, numeric=(), bounded=(), enums=None):
    result = dict(forced or {})
    enums = enums or {}
    for key in allowed:
        values = params.get(key)
        if not values:
            continue
        value = values[0]
        if len(value) > 128:
            return None
        if key in numeric and not re.fullmatch(r"[0-9]{1,10}", value):
            return None
        if key in enums and value not in enums[key]:
            return None
        if key in bounded:
            low, high = bounded[key]
            if not re.fullmatch(r"[0-9]{1,10}", value) or not (low <= int(value) <= high):
                return None
        result[key] = value
    result.setdefault("pageSize", "30")
    result.setdefault("index", "0")
    return result


def rewrite_downloads(body):
    try:
        data = json.loads(body)
    except (ValueError, UnicodeDecodeError):
        return body
    entries = data.get("data")
    if isinstance(entries, list):
        for entry in entries:
            if not isinstance(entry, dict):
                continue
            url = entry.get("downloadUrl")
            if isinstance(url, str) and valid_cdn_url(url):
                entry["downloadUrl"] = f"{PUBLIC_BASE}/download?token={sign_download(url)}"
    return json.dumps(data, separators=(",", ":")).encode("utf-8")


def fetch_api(path, query, timeout=20):
    url = f"{UPSTREAM_API}{path}"
    if query:
        url += "?" + urllib.parse.urlencode(query)
    request = urllib.request.Request(
        url,
        headers={
            "x-api-key": API_KEY,
            "Accept": "application/json",
            "User-Agent": "Catstrolith-Proxy/1.0",
        },
        method="GET",
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return response.status, response.read(4 * 1024 * 1024 + 1)
    except urllib.error.HTTPError as error:
        return error.code, error.read(8192)
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        log(f"upstream error for {path}: {error}")
        return 502, b'{"error":"CurseForge is currently unreachable."}'


def fetch_download(url):
    current = url
    for _ in range(6):
        if not valid_cdn_url(current):
            return 403, b'{"error":"Download host is not allowed."}', {}
        headers = {"User-Agent": "Catstrolith-Proxy/1.0"}
        if urllib.parse.urlsplit(current).hostname == "edge.forgecdn.net":
            headers["x-api-key"] = API_KEY
        request = urllib.request.Request(current, headers=headers, method="GET")
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                if response.status in (301, 302, 303, 307, 308):
                    location = response.headers.get("Location")
                    if not location:
                        return 502, b'{"error":"Invalid upstream redirect."}', {}
                    current = urllib.parse.urljoin(current, location)
                    continue
                length = response.headers.get("Content-Length")
                if length and int(length) > MAX_DOWNLOAD_BYTES:
                    return 413, b'{"error":"File is too large to proxy."}', {}
                chunks = []
                total = 0
                while True:
                    chunk = response.read(65536)
                    if not chunk:
                        break
                    total += len(chunk)
                    if total > MAX_DOWNLOAD_BYTES:
                        return 413, b'{"error":"File is too large to proxy."}', {}
                    chunks.append(chunk)
                out_headers = {
                    "Content-Type": response.headers.get("Content-Type", "application/java-archive"),
                    "Content-Disposition": response.headers.get("Content-Disposition", ""),
                }
                return 200, b"".join(chunks), out_headers
        except urllib.error.HTTPError as error:
            return error.code, b'{"error":"Download failed."}', {}
        except (urllib.error.URLError, TimeoutError, OSError, ValueError) as error:
            log(f"download error: {error}")
            return 502, b'{"error":"Could not reach the CurseForge CDN."}', {}
    return 502, b'{"error":"Too many upstream redirects."}', {}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "CatstrolithProxy"

    def log_message(self, fmt, *args):
        pass

    def client_ip(self):
        for header in ("CF-Connecting-IP", "X-Real-IP", "X-Forwarded-For"):
            value = self.headers.get(header, "")
            if value:
                candidate = value.split(",")[0].strip()
                if re.fullmatch(r"[0-9a-fA-F:.]+", candidate):
                    return candidate
        return self.client_address[0]

    def send_body(self, status, body, content_type="application/json", extra=None, cache=False):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "private, max-age=60" if cache else "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Access-Control-Allow-Origin", "*")
        for name, value in (extra or {}).items():
            if value:
                self.send_header(name, value)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def send_error_json(self, status, message, extra=None):
        body = json.dumps({"error": message}).encode("utf-8")
        self.send_body(status, body, extra=extra)

    def do_HEAD(self):
        self.handle_request(head=True)

    def do_GET(self):
        self.handle_request(head=False)

    def handle_request(self, head=False):
        ip = self.client_ip()
        parsed = urllib.parse.urlsplit(self.path)
        path = parsed.path
        if path.startswith("/api/curseforge"):
            path = path[len("/api/curseforge"):]
        if not path:
            path = "/"
        params = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)

        if path == "/health":
            self.send_body(200, b'{"ok":true}')
            return

        if self.command not in ("GET", "HEAD"):
            self.send_error_json(405, "Method not allowed")
            return

        route = "default"
        if path == "/v1/mods/search":
            route = "/v1/mods/search"
        elif re.fullmatch(r"/v1/mods/[1-9][0-9]{0,17}", path):
            route = "/v1/mods/info"
        elif re.fullmatch(r"/v1/mods/[1-9][0-9]{0,17}/files", path):
            route = "/v1/mods/files"
        elif path == "/download":
            route = "/download"

        limits = LISTENERS[route]
        allowed, retry = LIMITER.check(ip, limits)
        if not allowed:
            self.send_error_json(429, "Too many requests. Please retry later.", {"Retry-After": str(retry)})
            log(f"429 {ip} {route}")
            return

        try:
            if route == "/v1/mods/search":
                query = parse_query(
                    params, ALLOWED_SEARCH, forced=SEARCH_PARAMS,
                    numeric=("categoryId", "gameVersionTypeId"),
                    bounded={"pageSize": (1, 50), "index": (0, 10000)},
                    enums={
                        "sortField": {"1", "2", "3", "4", "5", "6", "7", "8", "9"},
                        "sortOrder": {"asc", "desc"},
                        "modLoaderType": {"1", "4", "5", "6"},
                    },
                )
                if query is None or not re.fullmatch(r"[A-Za-z0-9 _.'\"+-]{0,128}", query.get("searchFilter", "")):
                    self.send_error_json(400, "Invalid search parameters.")
                    return
                query.setdefault("searchFilter", "")
                key = "search?" + urllib.parse.urlencode(sorted(query.items()))
                cached = cache_get(key)
                if cached:
                    status, body = cached
                else:
                    status, body = fetch_api(path, query)
                if status == 200:
                    body = rewrite_downloads(body)
                    cache_put(key, status, body)
            elif route == "/v1/mods/info":
                key = "info" + path
                cached = cache_get(key)
                if cached:
                    status, body = cached
                else:
                    status, body = fetch_api(path, {})
                    if status == 200:
                        cache_put(key, status, body)
            elif route == "/v1/mods/files":
                query = parse_query(
                    params, ALLOWED_FILES,
                    numeric=("gameVersionTypeId", "fileId", "fileTypeId"),
                    bounded={"pageSize": (1, 50), "index": (0, 10000), "fileStatus": (1, 8)},
                    enums={
                        "sortField": {"1", "2", "3", "4", "5", "6", "7"},
                        "sortOrder": {"asc", "desc"},
                        "modLoaderType": {"1", "4", "5", "6"},
                    },
                )
                if query is None:
                    self.send_error_json(400, "Invalid file query parameters.")
                    return
                key = "files" + path + "?" + urllib.parse.urlencode(sorted(query.items()))
                cached = cache_get(key)
                if cached:
                    status, body = cached
                else:
                    status, body = fetch_api(path, query)
                if status == 200:
                    body = rewrite_downloads(body)
                    cache_put(key, status, body)
            elif route == "/download":
                tokens = params.get("token", [])
                url = verify_download(tokens[0]) if tokens else None
                if not url:
                    self.send_error_json(403, "Invalid or expired download link.")
                    log(f"403 {ip} bad download token")
                    return
                status, body, extra = fetch_download(url)
                if status != 200:
                    self.send_error_json(status, "Could not download the requested file.")
                    log(f"{status} {ip} download")
                    return
                self.send_body(status, body, extra.get("Content-Type", "application/java-archive"),
                               {"Content-Disposition": extra.get("Content-Disposition", "")}, cache=True)
                log(f"200 {ip} download {len(body)} bytes")
                return
            else:
                self.send_error_json(404, "Unknown endpoint.")
                return

            if status == 429:
                self.send_error_json(429, "CurseForge rate limit reached.", {"Retry-After": "5"})
            elif status >= 500:
                self.send_error_json(502, "CurseForge is currently unavailable.")
            else:
                self.send_body(status, body, cache=(status == 200))
            log(f"{status} {ip} {route}")
        except Exception as error:
            log(f"internal error {ip} {route}: {error!r}")
            self.send_error_json(500, "Internal proxy error.")


def main():
    log(f"listening on {HOST}:{PORT}, public base {PUBLIC_BASE}")
    server = ThreadingHTTPServer((HOST, PORT), Handler)
    server.daemon_threads = True
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
