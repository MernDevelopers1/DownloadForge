#!/usr/bin/env python3
"""Generate release-manifest.json from a release-dist directory and its SHA256SUMS.

Usage:
    python3 scripts/build-release-manifest.py \
        --dist release-dist \
        --version v0.2.0 \
        --repo MernDevelopers1/DownloadForge \
        --out release-dist/release-manifest.json
"""
import argparse
import hashlib
import json
import re
from datetime import datetime, timezone
from pathlib import Path
from typing import Optional


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def make_asset(path: Optional[Path], base_url: str) -> Optional[dict]:
    if path is None:
        return None
    return {
        "name": path.name,
        "url": f"{base_url}/{path.name}",
        "size": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dist", required=True, help="Directory containing release artifacts")
    parser.add_argument("--version", required=True, help="Git tag (e.g. v0.2.0)")
    parser.add_argument("--repo", required=True, help="GitHub owner/repo")
    parser.add_argument("--out", required=True, help="Output manifest JSON path")
    args = parser.parse_args()

    dist = Path(args.dist)
    files = sorted(
        p for p in dist.rglob("*")
        if p.is_file() and p.name not in {"release-manifest.json", "SHA256SUMS"}
    )

    def find(pattern: str) -> Optional[Path]:
        rx = re.compile(pattern, re.IGNORECASE)
        for p in files:
            if rx.search(p.name):
                return p
        return None

    base_url = f"https://github.com/{args.repo}/releases/download/{args.version}"
    checksums_path = dist / "SHA256SUMS"

    manifest = {
        "version": args.version,
        "publishedAt": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "releaseUrl": f"https://github.com/{args.repo}/releases/tag/{args.version}",
        "checksumsUrl": f"{base_url}/SHA256SUMS" if checksums_path.exists() else None,
        "isFallback": False,
        "assets": {
            "windows": {
                "installer": make_asset(find(r"DownloadForge-Setup-.*\.exe$") or find(r"\.exe$"), base_url),
                "portable": make_asset(find(r"windows.*portable\.zip$"), base_url),
            },
            "linux": {
                "deb": make_asset(find(r"\.deb$"), base_url),
                "portable": make_asset(find(r"linux.*portable\.tar\.gz$") or find(r"\.AppImage$"), base_url),
            },
            "android": {
                "arm64": make_asset(
                    find(r"arm64-v8a-release\.apk$")
                    or find(r"arm64-v8a-release-unsigned\.apk$")
                    or find(r"arm64-v8a-debug\.apk$"),
                    base_url,
                ),
                "x64": make_asset(
                    find(r"x86_64-release\.apk$")
                    or find(r"x86_64-release-unsigned\.apk$")
                    or find(r"x86_64-debug\.apk$"),
                    base_url,
                ),
            },
            "extension": {
                "chrome": make_asset(find(r"downloadforge-chrome\.zip$"), base_url),
                "edge": make_asset(find(r"downloadforge-edge\.zip$"), base_url),
                "firefox": make_asset(find(r"downloadforge-firefox\.zip$"), base_url),
            },
        },
    }

    out_path = Path(args.out)
    out_path.write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"wrote {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
