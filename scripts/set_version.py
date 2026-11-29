"""Stamp a stable release tag into Cargo metadata before building artifacts."""
import argparse
import os
from pathlib import Path
import re
import tempfile
import tomllib


def release_version(tag):
    match = re.fullmatch(r"v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", tag)
    if not match:
        raise ValueError("Use a stable vMAJOR.MINOR.PATCH tag, e.g. v0.2.0")
    numbers = tuple(map(int, match.groups()))
    if any(value > limit for value, limit in zip(numbers, (255, 255, 65535))):
        raise ValueError("MSI versions must fit 255.255.65535")
    return ".".join(map(str, numbers))


def replace_file(path, text):
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, delete=False) as output:
        output.write(text)
        name = output.name
    os.replace(name, path)


def stamp(root, tag):
    version = release_version(tag)
    manifest_path, lock_path = root / "Cargo.toml", root / "Cargo.lock"
    manifest, lock = manifest_path.read_text(encoding="utf-8"), lock_path.read_text(encoding="utf-8")
    package = tomllib.loads(manifest)["package"]
    package_block = re.search(r"(?ms)^\[package\]\s*\n(.*?)(?=^\[|\Z)", manifest)
    if not package_block:
        raise ValueError("Cargo package block is missing")
    block, count = re.subn(r'(?m)^version\s*=\s*"[^"\n]+"', f'version = "{version}"', package_block.group(1))
    if count != 1:
        raise ValueError("Expected exactly one package version")
    manifest = manifest[:package_block.start(1)] + block + manifest[package_block.end(1):]
    pattern = r'(?m)(^name = "' + re.escape(package["name"]) + r'"\nversion = ")[^"\n]+(")'
    lock, count = re.subn(pattern, lambda match: match[1] + version + match[2], lock)
    if count != 1:
        raise ValueError("Expected exactly one root package in Cargo.lock")
    assert tomllib.loads(manifest)["package"]["version"] == version
    assert next(item for item in tomllib.loads(lock)["package"] if item["name"] == package["name"])["version"] == version
    replace_file(manifest_path, manifest)
    replace_file(lock_path, lock)
    return version


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    options = parser.parse_args()
    try:
        print(stamp(options.root, options.tag))
    except (ValueError, KeyError) as error:
        parser.exit(2, f"{error}\n")
