"""Format Thai project reports: upload a .docx (or paste text) and get a tidy .docx back.

A thin wrapper around `wordcraft-cli run`, which does the work. Standard library only.
Nothing is kept: each request works in its own temporary folder, deleted before the reply ends.
"""
import json
import os
import shutil
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

CLI = os.environ.get("WORDCRAFT_CLI", "/usr/local/bin/wordcraft-cli")
PORT = int(os.environ.get("PORT", "10000"))
MAX_BYTES = int(os.environ.get("MAX_UPLOAD_MB", "20")) * 1024 * 1024
MAX_TEXT = 2 * 1024 * 1024
TIMEOUT = int(os.environ.get("CLI_TIMEOUT", "120"))
# The free Render plan has 512 MB: format two files at a time at most.
SLOTS = threading.BoundedSemaphore(int(os.environ.get("MAX_JOBS", "2")))
STATIC = Path(__file__).with_name("index.html")
DOCX = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"


def commands(mode):
    """The report.format params for a mode: 'full' does everything, 'tidy' only cleans and marks headings."""
    if mode == "tidy":
        return [{"command": "report.format", "params": {"styles": False, "page": False, "numbers": False}}]
    return ["report.format"]


def run_cli(source, mode):
    """Format `source` (a .docx or .txt file's bytes) and return the .docx bytes, or raise ValueError(message)."""
    work = tempfile.mkdtemp(prefix="fmt-")
    try:
        name = "in.docx" if source[:2] == b"PK" else "in.txt"
        Path(work, name).write_bytes(source)
        script = {"file": name, "commands": commands(mode), "save": ["out.docx"]}
        Path(work, "script.json").write_text(json.dumps(script))
        try:
            done = subprocess.run(
                [CLI, "run", "--script", "script.json"], cwd=work, capture_output=True, timeout=TIMEOUT, check=False
            )
        except subprocess.TimeoutExpired:
            raise ValueError("The file took too long to process.") from None
        out = Path(work, "out.docx")
        if done.returncode != 0 or not out.exists():
            raise ValueError("The file could not be opened or formatted. Is it a valid, unprotected .docx?")
        return out.read_bytes()
    finally:
        shutil.rmtree(work, ignore_errors=True)


class Handler(BaseHTTPRequestHandler):
    server_version = "report-formatter"

    def log_message(self, fmt, *args):  # never log file names or contents
        pass

    def reply(self, code, body=b"", ctype="text/plain; charset=utf-8", extra=None):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path = urlparse(self.path).path
        if path == "/health":
            return self.reply(200, b"ok")
        if path in ("/", "/index.html"):
            return self.reply(200, STATIC.read_bytes(), "text/html; charset=utf-8")
        self.reply(404, b"not found")

    def do_POST(self):
        url = urlparse(self.path)
        if url.path not in ("/format", "/from-text"):
            return self.reply(404, b"not found")
        mode = parse_qs(url.query).get("mode", ["full"])[0]
        if mode not in ("full", "tidy"):
            return self.reply(400, b"mode must be full or tidy")
        try:
            size = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            size = -1
        limit = MAX_TEXT if url.path == "/from-text" else MAX_BYTES
        if size <= 0 or size > limit:
            return self.reply(413, f"The file must be between 1 byte and {limit // (1024 * 1024)} MB.".encode())
        body = self.rfile.read(size)
        if url.path == "/format" and body[:2] != b"PK":
            return self.reply(400, b"That is not a .docx file.")
        if url.path == "/from-text":
            try:
                body.decode("utf-8")
            except UnicodeDecodeError:
                return self.reply(400, b"The text must be UTF-8.")
            if body[:2] == b"PK":
                return self.reply(400, b"That is not text.")
        if not SLOTS.acquire(timeout=30):
            return self.reply(503, b"Busy: try again in a moment.", extra={"Retry-After": "10"})
        try:
            result = run_cli(body, mode)
        except ValueError as e:
            return self.reply(422, str(e).encode())
        finally:
            SLOTS.release()
        self.reply(200, result, DOCX, {"Content-Disposition": 'attachment; filename="report.docx"'})


if __name__ == "__main__":
    ThreadingHTTPServer(("0.0.0.0", PORT), Handler).serve_forever()
