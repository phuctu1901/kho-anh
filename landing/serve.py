#!/usr/bin/env python3
"""Local/LAN HTTP server for the Kho Anh landing page and direct .exe downloads.

Serves static files from `landing/` and streams `KhoAnh-Setup-*.exe` / `Krokiet-*.exe`
from `../dist/` under `/downloads/<filename>` with `Accept-Ranges: bytes` (HTTP 206)
so browsers and download managers can pause and resume the 1.60 GiB installer.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import mimetypes
import os
import re
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlparse

LANDING_DIR = Path(__file__).resolve().parent
DIST_DIR = LANDING_DIR.parent / "dist"

ALLOWED_DOWNLOADS: dict[str, str] = {
    "KhoAnh-Setup-0.1.0-x64-full-ai.exe": "KhoAnh-Setup-0.1.0-x64-full-ai.exe",
    "Krokiet-kho-anh-windows-x64.exe": "Krokiet-kho-anh-windows-x64.exe",
    "Krokiet-kho-anh.dmg": "Krokiet-kho-anh.dmg",
}

_HASH_CACHE: dict[str, tuple[int, int, str]] = {}
RANGE_RE = re.compile(r"^bytes=(\d*)-(\d*)$")


def file_sha256(path: Path) -> str:
    st = path.stat()
    key = str(path)
    cached = _HASH_CACHE.get(key)
    if cached and cached[0] == st.st_size and cached[1] == st.st_mtime_ns:
        return cached[2]
    sidecar = path.with_suffix(path.suffix + ".sha256")
    if sidecar.is_file() and sidecar.stat().st_mtime_ns >= st.st_mtime_ns:
        digest = sidecar.read_text(encoding="utf-8").strip().split()[0].lower()
        if len(digest) == 64:
            _HASH_CACHE[key] = (st.st_size, st.st_mtime_ns, digest)
            return digest
    h = hashlib.sha256()
    with path.open("rb") as f:
        while chunk := f.read(4 * 1024 * 1024):
            h.update(chunk)
    digest = h.hexdigest().lower()
    try:
        sidecar.write_text(f"{digest}  {path.name}\n", encoding="utf-8")
    except OSError:
        pass
    _HASH_CACHE[key] = (st.st_size, st.st_mtime_ns, digest)
    return digest


def format_gib(size: int) -> str:
    if size >= 1024**3:
        return f"{size / (1024**3):.2f} GiB".replace(".", ",")
    return f"{size / (1024**2):.0f} MiB"


class LandingHandler(BaseHTTPRequestHandler):
    server_version = "KhoAnhLanding/1.0"

    def do_HEAD(self) -> None:
        self._handle(send_body=False)

    def do_GET(self) -> None:
        self._handle(send_body=True)

    def _handle(self, *, send_body: bool) -> None:
        parsed = urlparse(self.path)
        raw_path = unquote(parsed.path)

        if raw_path == "/api/release-info":
            self._serve_release_info(send_body=send_body)
            return

        if raw_path.startswith("/downloads/"):
            name = raw_path.removeprefix("/downloads/")
            target_name = ALLOWED_DOWNLOADS.get(name)
            if not target_name:
                self._send_json(HTTPStatus.NOT_FOUND, {"error": "Không tìm thấy gói cài đặt yêu cầu."}, send_body)
                return
            target = (DIST_DIR / target_name).resolve()
            if not target.is_file() or target.parent != DIST_DIR.resolve():
                self._send_json(
                    HTTPStatus.NOT_FOUND,
                    {"error": f"Tệp {target_name} chưa có trong thư mục dist/."},
                    send_body,
                )
                return
            self._stream_file(target, attachment_name=target_name, send_body=send_body)
            return

        rel = "index.html" if raw_path in ("", "/") else raw_path.lstrip("/")
        candidate = (LANDING_DIR / rel).resolve()
        if not str(candidate).startswith(str(LANDING_DIR.resolve())) or not candidate.is_file():
            self.send_error(HTTPStatus.NOT_FOUND, "Not Found")
            return
        self._stream_file(candidate, attachment_name=None, send_body=send_body)

    def _serve_release_info(self, *, send_body: bool) -> None:
        assets: dict[str, dict[str, object]] = {}
        for public_name, filename in ALLOWED_DOWNLOADS.items():
            path = DIST_DIR / filename
            if path.is_file():
                size = path.stat().st_size
                assets[public_name] = {
                    "available": True,
                    "filename": public_name,
                    "url": f"/downloads/{public_name}",
                    "bytes": size,
                    "sizeLabel": format_gib(size),
                    "sha256": file_sha256(path),
                }
            else:
                assets[public_name] = {
                    "available": False,
                    "filename": public_name,
                }
        self._send_json(HTTPStatus.OK, {"version": "0.1.0", "assets": assets}, send_body)

    def _send_json(self, status: HTTPStatus, payload: object, send_body: bool) -> None:
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if send_body:
            self.wfile.write(body)

    def _stream_file(self, path: Path, *, attachment_name: str | None, send_body: bool) -> None:
        size = path.stat().st_size
        if attachment_name:
            ctype = "application/octet-stream"
        else:
            guessed, _ = mimetypes.guess_type(str(path))
            ctype = guessed or "application/octet-stream"
            if ctype.startswith("text/") or ctype in ("application/javascript", "image/svg+xml"):
                ctype = f"{ctype}; charset=utf-8"

        range_header = self.headers.get("Range")
        start, end = 0, size - 1
        status = HTTPStatus.OK

        if range_header and size > 0:
            m = RANGE_RE.match(range_header.strip())
            if not m:
                self.send_response(HTTPStatus.REQUESTED_RANGE_NOT_SATISFIABLE)
                self.send_header("Content-Range", f"bytes */{size}")
                self.end_headers()
                return
            s_raw, e_raw = m.groups()
            if s_raw == "" and e_raw != "":
                suffix = int(e_raw)
                start = max(0, size - suffix)
            elif s_raw != "":
                start = int(s_raw)
                end = int(e_raw) if e_raw != "" else size - 1
            if start > end or start >= size:
                self.send_response(HTTPStatus.REQUESTED_RANGE_NOT_SATISFIABLE)
                self.send_header("Content-Range", f"bytes */{size}")
                self.end_headers()
                return
            end = min(end, size - 1)
            status = HTTPStatus.PARTIAL_CONTENT

        length = 0 if size == 0 else (end - start + 1)
        self.send_response(status)
        self.send_header("Content-Type", ctype)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(length))
        if status == HTTPStatus.PARTIAL_CONTENT:
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        if attachment_name:
            self.send_header("Content-Disposition", f'attachment; filename="{attachment_name}"')
            self.send_header("X-Content-Type-Options", "nosniff")
        else:
            self.send_header("Cache-Control", "no-cache")
        self.end_headers()

        if not send_body or length == 0:
            return

        remaining = length
        with path.open("rb") as f:
            f.seek(start)
            while remaining > 0:
                chunk = f.read(min(1024 * 1024, remaining))
                if not chunk:
                    break
                try:
                    self.wfile.write(chunk)
                except (BrokenPipeError, ConnectionResetError):
                    break
                remaining -= len(chunk)

    def log_message(self, fmt: str, *args: object) -> None:
        if os.environ.get("KHO_ANH_QUIET") == "1":
            return
        super().log_message(fmt, *args)


def main() -> None:
    mimetypes.add_type("image/svg+xml", ".svg")
    mimetypes.add_type("text/javascript", ".js")
    parser = argparse.ArgumentParser(description="Serve Kho Anh landing page and .exe downloads.")
    parser.add_argument("--host", default="0.0.0.0", help="Bind address (default: 0.0.0.0)")
    parser.add_argument("--port", type=int, default=8088, help="Port (default: 8088)")
    args = parser.parse_args()

    # Pre-warm SHA-256 sidecars if installer exists so /api/release-info responds immediately.
    for filename in ALLOWED_DOWNLOADS.values():
        candidate = DIST_DIR / filename
        if candidate.is_file():
            digest = file_sha256(candidate)
            print(f"[ready] {filename} ({format_gib(candidate.stat().st_size)}) sha256={digest[:16]}…")

    httpd = ThreadingHTTPServer((args.host, args.port), LandingHandler)
    print(f"Kho Ảnh Landing running at http://127.0.0.1:{args.port}")
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
