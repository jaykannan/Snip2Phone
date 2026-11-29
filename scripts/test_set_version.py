import tempfile
from pathlib import Path
import tomllib
import unittest
from set_version import release_version, stamp


class ReleaseVersionTests(unittest.TestCase):
    def test_rejects_versions_that_cannot_upgrade_as_stable_msis(self):
        for tag in ("1.2.3", "v1.2", "v01.2.3", "v1\u0661.2.3", "v1.2.3-rc.1", "v1.2.3+build", "v256.0.0", "v1.256.0", "v1.2.65536", "v1.2.3/../../x"):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                release_version(tag)
        self.assertEqual(release_version("v255.255.65535"), "255.255.65535")

    def test_stamps_only_the_root_package_without_changing_dependencies(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            (root / "Cargo.toml").write_text('[package]\nname = "snip2phone"\nversion = "0.1.0"\n\n[dependencies]\nexample = { version = "1.2" }\n', encoding="utf-8")
            (root / "Cargo.lock").write_text('version = 4\n\n[[package]]\nname = "example"\nversion = "1.2.3"\n\n[[package]]\nname = "snip2phone"\nversion = "0.1.0"\n', encoding="utf-8")
            self.assertEqual(stamp(root, "v2.3.4"), "2.3.4")
            self.assertEqual(stamp(root, "v2.3.4"), "2.3.4")
            manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
            lock = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))
            self.assertEqual(manifest["package"]["version"], "2.3.4")
            self.assertEqual(manifest["dependencies"]["example"]["version"], "1.2")
            self.assertEqual([item["version"] for item in lock["package"]], ["1.2.3", "2.3.4"])


if __name__ == "__main__":
    unittest.main()
