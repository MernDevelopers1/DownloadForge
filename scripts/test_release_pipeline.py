from pathlib import Path
import json
import tempfile
import unittest
import zipfile
import release
from release_notes import category, previous_release


class ReleasePipeline(unittest.TestCase):
    def test_unpublished_tags_do_not_hide_release_notes(self):
        tags = ["v0.2.1", "v0.2.0", "v0.1.2"]
        self.assertEqual(previous_release(tags, {"v0.2.0", "v0.1.2"}), "v0.2.0")
        self.assertIsNone(previous_release(tags, set()))

    def test_apksigner_build_tools_34_and_37(self):
        for label in ("Signer #1", "V2 Signer:"):
            with self.subTest(label=label):
                release.verify_signer(f"{label} certificate SHA-256 digest: {release.SIGNER}\n")

    def test_reject_untrusted_or_ambiguous_signers(self):
        valid = f"V2 Signer: certificate SHA-256 digest: {release.SIGNER}"
        for report in ("", valid[:-1], valid.replace(release.SIGNER, "0" * 64),
                       valid.replace("V2 Signer:", "Source Stamp Signer:"),
                       valid + "\n" + valid, valid + "\nSigner #2 certificate SHA-256 digest: " + "f" * 64):
            with self.subTest(report=report), self.assertRaises(ValueError):
                release.verify_signer(report)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.source = Path(tmp.name) / "input"
        self.source.mkdir()
        self.out = Path(tmp.name) / "dist"
        self.ver = release.version()
        self.names = release.routes(self.ver)
        for name in self.names.values():
            path = self.source / name
            if path.suffix in (".apk", ".zip"):
                with zipfile.ZipFile(path, "w") as z:
                    if path.suffix == ".apk":
                        z.writestr("AndroidManifest.xml", "fixture")
                        z.writestr("lib/"+name[4:-12]+"/libdownload_jni.so", "fixture")
                    elif "portable" in name:
                        for file in ["downloadforge.exe","download_ffi.dll","downloadforge-bridge.exe"]:
                            z.writestr(file, "fixture")
                    else:
                        z.writestr("manifest.json", json.dumps({"version": self.ver}))
            else:
                path.write_bytes({".exe": b"MZ", ".gz": b"\x1f\x8b", ".deb": b"!<arch>\n"}[path.suffix])

    def prepare(self):
        release.prepare(self.source, self.out, "example/test", "v" + self.ver)

    def test_public_allowlist_and_checksums(self):
        for extra in ("app-arm64-v8a-debug.apk", "app-x86_64-release-unsigned.apk", "local.txt"):
            (self.source / extra).touch()
        self.prepare()
        hashes = (self.out / "SHA256SUMS").read_text().splitlines()
        expected = set(self.names.values()) | {"release-manifest.json"}
        self.assertEqual({p.name for p in self.out.iterdir()}, expected | {"SHA256SUMS"})
        self.assertEqual(hashes, [f"{release.digest(self.out / n)}  {n}" for n in sorted(expected)])

    def test_missing_apk_rejected(self):
        (self.source / self.names["android-arm64"]).unlink()
        with self.assertRaisesRegex(ValueError, "exactly one"):
            self.prepare()

    def test_duplicate_file_rejected(self):
        (self.source / "copy").mkdir()
        (self.source / "copy" / self.names["windows"]).touch()
        with self.assertRaisesRegex(ValueError, "exactly one"):
            self.prepare()

    def test_mismatched_tag_rejected(self):
        with self.assertRaisesRegex(ValueError, "Tag"):
            release.check("v999.998.997")
        self.assertEqual(category("fix(android): handle downloads"), "Android")

    def test_reject_invalid_installer(self):
        (self.source / self.names["windows"]).write_bytes(b"<html>Error</html>")
        with self.assertRaisesRegex(ValueError, "header"):
            self.prepare()
