"""Prepare a version, verify a release, or smoke-test the deployed links. Python 3.11+."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time
import sys
import tomllib
import urllib.request
import urllib.error
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = r"(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}"
SIGNER = "74b8cecc4d3024677742522f084bed11713f495168311be87d8289313d55680e"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def version():
    return tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]


def fields():
    ver = version()
    require(re.fullmatch(VERSION, ver), "Expected a stable three-part workspace version")
    gradle = (ROOT / "android/app/build.gradle.kts").read_text("utf8")
    android = re.search(r'versionName = "([^"]+)"', gradle)[1]
    code = int(re.search(r'versionCode = (\d+)', gradle)[1])
    return ver, android, code


def replacements(ver, android, code):
    return {
        "Cargo.toml": [(r'^version = "([^"]+)"', ver)],
        "desktop/CMakeLists.txt": [(r"project\(DownloadForgeDesktop VERSION ([\d.]+)", ver)],
        "packaging/windows/installer.nsi": [(r'!define PRODUCT_VERSION "([\d.]+)"', ver)],
        "extension/manifest.json": [(r'"version": "([^"]+)"', ver)],
        "extension/manifest.firefox.json": [(r'"version": "([^"]+)"', ver)],
        "android/app/build.gradle.kts": [(r'versionName = "([^"]+)"', android),
                                         (r"versionCode = (\d+)", str(code))],
    }


def render(values):
    output = {}
    for name, specs in replacements(*values).items():
        path = ROOT / name
        text = path.read_bytes().decode("utf8")
        for pattern, replacement in specs:
            matches = list(re.finditer(pattern, text, re.M))
            require(len(matches) == 1, f"Cannot uniquely identify {pattern} in {name}")
            start, end = matches[0].span(1)
            text = text[:start] + replacement + text[end:]
        output[path] = text.encode("utf8")
    return output


def check(tag=None):
    values = fields()
    if tag:
        require(tag == "v" + values[0], "Tag must match the workspace version")
    for path, expected in render(values).items():
        require(path.read_bytes() == expected, f"Version mismatch in {path.name}")
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text("utf8"))
    for crate in lock["package"]:
        if "source" not in crate and crate["name"].startswith("download-"):
            require(crate["version"] == values[0], "Stale Cargo.lock")
    return values


def bump(ver, android):
    old, prior, code = check()
    for new, current in ((ver, old), (android, prior)):
        require(re.fullmatch(VERSION, new) and tuple(map(int, new.split("."))) >
                tuple(map(int, current.split("."))), f"Choose a version above {current}")
    require(code < 2100000000, "Android version code exhausted")
    require(not subprocess.check_output(["git", "tag", "--list", "v" + ver], cwd=ROOT),
            "Tag already exists")
    output = render((ver, android, code + 1))
    lock = ROOT / "Cargo.lock"
    paths = [*output, lock]
    require(not subprocess.check_output(["git", "status", "--porcelain", "--", *paths], cwd=ROOT),
            "Save existing edits to the version files first")
    original = {p: p.read_bytes() for p in paths}
    try:
        for path, contents in output.items():
            path.write_bytes(contents)
        subprocess.run(["cargo", "test", "--offline", "-p", "download-ffi", "--lib",
                        "test_version_export"], cwd=ROOT, check=True)
        check("v" + ver)
    except BaseException:
        for path, contents in original.items():
            path.write_bytes(contents)
        raise
    print(f"Prepared v{ver} and Android {android} ({code+1}). Review before committing.")


def routes(ver):
    return {
        "windows": f"DownloadForge-Setup-{ver}-x64.exe",
        "windows-portable": f"DownloadForge-{ver}-windows-x64-portable.zip",
        "linux-deb": f"downloadforge_{ver}_amd64.deb",
        "linux-portable": f"DownloadForge-{ver}-linux-x86_64-portable.tar.gz",
        "android-arm64": "app-arm64-v8a-release.apk",
        "android-x64": "app-x86_64-release.apk",
        **{f"ext-{b}": f"downloadforge-{b}.zip" for b in ("chrome", "edge", "firefox")},
    }


def digest(path):
    with path.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest()


def verify_package(path, ver):
    require(path.stat().st_size, f"Empty package {path.name}")
    if path.suffix in (".zip", ".apk"):
        with zipfile.ZipFile(path) as archive:
            require(archive.testzip() is None, f"Corrupt package {path.name}")
            if path.suffix == ".apk":
                abi = path.name.split("app-")[1].split("-release")[0]
                required = {"AndroidManifest.xml", f"lib/{abi}/libdownload_jni.so"}
            elif "portable" in path.name:
                required = {"downloadforge.exe", "download_ffi.dll", "downloadforge-bridge.exe"}
            else:
                required = {"manifest.json"}
                require(json.loads(archive.read("manifest.json"))["version"] == ver,
                        f"Wrong extension version in {path.name}")
            require(required.issubset(archive.namelist()), f"Missing files in {path.name}")
    else:
        with path.open("rb") as file:
            magic = {".exe": b"MZ", ".gz": b"\x1f\x8b", ".deb": b"!<arch>\n"}[path.suffix]
            require(file.read(len(magic)) == magic, f"Invalid header in {path.name}")


def prepare(source, dist, repo, tag):
    require(tag, "Expected a release tag")
    ver = check(tag)[0]
    require(not dist.exists(), "Use a fresh release directory")
    dist.mkdir()
    import shutil
    for name in routes(ver).values():
        matches = list(source.rglob(name))
        require(len(matches) == 1 and matches[0].is_file() and not matches[0].is_symlink(),
                f"Expected exactly one {name}")
        verify_package(matches[0], ver)
        shutil.copyfile(matches[0], dist / name)
    sums = dist / "SHA256SUMS"
    sums.touch()
    manifest = dist / "release-manifest.json"
    subprocess.run([sys.executable, str(ROOT / "scripts/build-release-manifest.py"),
                    "--dist", str(dist), "--version", tag, "--repo", repo,
                    "--out", str(manifest)], check=True)
    data = json.loads(manifest.read_text("utf8"))
    assets = [a for group in data["assets"].values() for a in group.values()]
    require(all(assets) and {a["name"] for a in assets} == set(routes(ver).values()),
            "Incomplete release manifest")
    hashes = {p.name: digest(p) for p in sorted(dist.iterdir(), key=lambda item: item.name) if p != sums}
    require(all(hashes[a["name"]] == a["sha256"] for a in assets), "Manifest checksum mismatch")
    sums.write_text("".join(f"{sha}  {name}\n" for name, sha in hashes.items()),
                    encoding="ascii", newline="\n")


def verify_signer(output):
    # Build Tools 34 prints "Signer #1", 37 prints "V2 Signer:" for the same APK.
    # Reject ambiguous reports, including unrecognized additional certificate lines.
    lines = [line.strip() for line in output.splitlines() if "certificate SHA-256 digest:" in line]
    require(len(lines) == 1, "Expected exactly one APK signing certificate")
    match = re.fullmatch(r"(?:Signer #1|V[234] Signer:) certificate SHA-256 digest: ([0-9a-fA-F]{64})", lines[0])
    require(match is not None, "Unrecognized apksigner certificate report")
    require(match[1].lower() == SIGNER, "Unexpected DownloadForge signing certificate")


def apk(path, tools):
    _, android, code = fields()
    signature = subprocess.check_output([tools / ("apksigner.bat" if os.name == "nt" else "apksigner"), "verify", "--print-certs", path], text=True)
    verify_signer(signature)
    info = subprocess.check_output([tools / ("aapt.exe" if os.name == "nt" else "aapt"), "dump", "badging", path], text=True, encoding="utf8")
    require(f"package: name='com.downloadforge.app' versionCode='{code}' versionName='{android}'" in info,
            "Package identity or version mismatch")
    require("application-debuggable" not in info, "Release is debuggable")
    abi = path.name.removeprefix("app-").removesuffix("-release.apk")
    require(f"native-code: '{abi}'" in info, "APK ABI mismatch")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def verify_site(site, repo, tag):
    ver = check(tag)[0]
    opener = urllib.request.build_opener(NoRedirect)
    pending = {**routes(ver), "checksums": "SHA256SUMS"}
    for attempt in range(13):
        for slug, filename in list(pending.items()):
            request = urllib.request.Request(f"{site.rstrip('/')}/download/{slug}", method="HEAD")
            try:
                with opener.open(request, timeout=8):
                    pass
            except urllib.error.HTTPError as e:
                expected = f"https://github.com/{repo}/releases/download/{tag}/{filename}"
                if e.code == 302 and e.headers.get("Location") == expected:
                    del pending[slug]
                e.close()
            except (OSError, TimeoutError):
                pass
        if not pending:
            print("All ten release redirects verified")
            return
        if attempt < 12:
            time.sleep(30)
    raise ValueError(f"Check deployed links: {sorted(pending)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=["version", "bump", "check", "prepare", "apk", "site"])
    parser.add_argument("--version")
    parser.add_argument("--android")
    parser.add_argument("--tag", default=os.environ.get("GITHUB_REF_NAME") if os.environ.get("GITHUB_REF_TYPE") == "tag" else None)
    parser.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", "MernDevelopers1/DownloadForge"))
    parser.add_argument("--site", default="https://download-forge.vercel.app")
    parser.add_argument("--source", type=Path, default=Path("artifacts"))
    parser.add_argument("--dist", type=Path, default=Path("release-dist"))
    parser.add_argument("--tools", type=Path)
    args = parser.parse_args()
    if args.action == "version":
        print(version())
    elif args.action == "bump":
        require(args.version and args.android, "Supply --version and --android")
        bump(args.version, args.android)
    elif args.action == "check":
        print(check(args.tag))
    elif args.action == "prepare":
        prepare(args.source, args.dist, args.repo, args.tag)
    elif args.action == "apk":
        apk(args.source, args.tools)
    else:
        verify_site(args.site, args.repo, args.tag)
