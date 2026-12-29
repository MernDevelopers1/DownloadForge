"""Offline checks for release-only source boundaries and generated download metadata."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]


class ReleaseSafety(unittest.TestCase):
    def test_debug_receiver_is_scoped_to_debug(self):
        src = ROOT / "android/app/src"
        receiver = "java/com/downloadforge/app/TestDownloadReceiver.kt"
        for variant in ("main", "release", "debug"):
            manifest = src / variant / "AndroidManifest.xml"
            names = [] if not manifest.exists() else [
                item.attrib["{http://schemas.android.com/apk/res/android}name"]
                for item in ET.parse(manifest).iter("receiver")
            ]
            self.assertEqual(any(n.endswith(".TestDownloadReceiver") for n in names), variant == "debug")
            self.assertEqual((src / variant / receiver).exists(), variant == "debug")

    def test_apk_manifest_requires_release_artifacts(self):
        with tempfile.TemporaryDirectory() as temp:
            dist = Path(temp)
            output = dist / "release-manifest.json"
            for arch in ("arm64-v8a", "x86_64"):
                for kind in ("release-unsigned", "debug"):
                    (dist / f"app-{arch}-{kind}.apk").touch()
            for signed in (False, True):
                if signed:
                    (dist / "app-arm64-v8a-release.apk").touch()
                subprocess.run([sys.executable, str(ROOT / "scripts/build-release-manifest.py"),
                                "--repo", "test/test", "--dist", temp, "--out", str(output),
                                "--version", "v1"], check=True)
                assets = json.loads(output.read_text())["assets"]["android"]
                self.assertIsNone(assets["x64"])
                if signed:
                    self.assertEqual(assets["arm64"]["name"], "app-arm64-v8a-release.apk")
                else:
                    self.assertIsNone(assets["arm64"])


if __name__ == "__main__":
    unittest.main()
