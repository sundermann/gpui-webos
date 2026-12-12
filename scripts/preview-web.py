#!/usr/bin/env python3
"""Build a GPUI example and preview it locally with an installed font."""

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import shutil
import subprocess
import tomllib
from urllib.parse import urlsplit


ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"


def system_font():
    candidates = [
        Path("/System/Library/Fonts/Supplemental/Arial.ttf"),
        Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts/arial.ttf",
        Path("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        Path("/usr/share/fonts/dejavu/DejaVuSans.ttf"),
    ]
    return next((path for path in candidates if path.is_file()), None)


def bindgen(target_dir):
    # The CLI and the crate must use the same binding format.
    with (ROOT / "Cargo.lock").open("rb") as lockfile:
        packages = tomllib.load(lockfile)["package"]
    version = next(p["version"] for p in packages if p["name"] == "wasm-bindgen")
    tools = target_dir / "web-tools"
    local = tools / "bin" / ("wasm-bindgen.exe" if os.name == "nt" else "wasm-bindgen")
    for binary in (shutil.which("wasm-bindgen"), local):
        if not binary or not Path(binary).is_file():
            continue
        installed = subprocess.check_output([binary, "--version"], text=True).strip()
        if installed == f"wasm-bindgen {version}":
            return binary
    subprocess.run([
        "cargo", "install", "--locked", "--root", tools, "--bin", "wasm-bindgen",
        "--version", version, "wasm-bindgen-cli",
    ], cwd=ROOT, check=True)
    return local


def build(example):
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    output = target_dir / "web" / example
    subprocess.run([
        "cargo", "build", "--locked", "--release", "--target", TARGET,
        "--example", example, "--target-dir", target_dir,
    ], cwd=ROOT, check=True)
    subprocess.run([
        bindgen(target_dir), "--target", "web", "--no-typescript", "--out-dir", output,
        "--out-name", "example", target_dir / TARGET / f"release/examples/{example}.wasm",
    ], check=True)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--example", choices=("counter", "drop_four"), default="counter")
    parser.add_argument("--port", type=int, default=8000)
    parser.add_argument("--font", type=Path, default=system_font(), help="Local TTF or OTF file")
    args = parser.parse_args()
    if not args.font or not args.font.is_file():
        parser.error("Pass --font with the path to an installed TTF or OTF file")

    output = build(args.example)
    # Serve only the preview and read the font in place. Keep it out of build artifacts.
    files = {
        "/": (ROOT / "examples/web/index.html", "text/html; charset=utf-8"),
        "/example.js": (output / "example.js", "text/javascript"),
        "/example_bg.wasm": (output / "example_bg.wasm", "application/wasm"),
        "/system-font": (args.font, "application/octet-stream"),
    }

    class Preview(BaseHTTPRequestHandler):
        def do_GET(self):
            entry = files.get(urlsplit(self.path).path)
            if entry is None:
                self.send_error(404)
                return
            path, content_type = entry
            with path.open("rb") as source:
                self.send_response(200)
                self.send_header("Content-Type", content_type)
                self.send_header("Content-Length", str(path.stat().st_size))
                self.send_header("Cache-Control", "no-store")
                self.end_headers()
                shutil.copyfileobj(source, self.wfile)

    with ThreadingHTTPServer(("127.0.0.1", args.port), Preview) as server:
        print(f"http://127.0.0.1:{server.server_port}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
