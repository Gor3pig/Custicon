import json
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "build-aux" / "cargo-sources.json"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
VENDOR = "cargo/vendor"
CONFIG = "\n".join(
    [
        "[source.crates-io]",
        'replace-with = "vendored-sources"',
        "",
        "[source.vendored-sources]",
        'directory = "/run/build/custicon/cargo/vendor"',
        "",
    ]
)


def sources(lock: dict) -> list[dict]:
    found = []
    for package in lock["package"]:
        if "source" not in package:
            continue
        name, version = package["name"], package["version"]
        if package["source"] != REGISTRY:
            raise SystemExit(f"{name} {version} does not come from crates.io: {package['source']}")
        folder = f"{VENDOR}/{name}-{version}"
        found.append(
            {
                "type": "archive",
                "archive-type": "tar-gzip",
                "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
                "sha256": package["checksum"],
                "dest": folder,
            }
        )
        checksum = json.dumps({"package": package["checksum"], "files": {}})
        found.append({"type": "inline", "contents": checksum, "dest": folder, "dest-filename": ".cargo-checksum.json"})
    found.append({"type": "inline", "contents": CONFIG, "dest": "cargo", "dest-filename": "config.toml"})
    return found


def main() -> int:
    text = json.dumps(sources(tomllib.loads((ROOT / "Cargo.lock").read_text())), indent=1) + "\n"
    if "--check" in sys.argv[1:]:
        if TARGET.exists() and TARGET.read_text() == text:
            return 0
        print("build-aux/cargo-sources.json does not match Cargo.lock: run build-aux/update-cargo-sources.py")
        return 1
    TARGET.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
