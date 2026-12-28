#!/usr/bin/env python3
"""Bring packaging/flatpak/cargo-sources.json in line with Cargo.lock.

The Flatpak builds offline (`cargo --offline --locked`), so it needs every
package in Cargo.lock as a source, in the format of
flatpak-builder-tools' flatpak-cargo-generator.py: the crate's archive with
its sha256 (Cargo.lock's checksum) and an inline `.cargo-checksum.json`.
Skaera is its Git repository, at the commit Cargo.lock has, with its tag if it's
pinned by one; Cargo is told to find its crates there. This writes exactly that set, keeping crates.io entries
already there, and prints what it added and removed.

Run from the repository's root:

    python3 scripts/sync-cargo-sources.py

It needs nothing beyond Python 3.11 (for tomllib) and no network.
"""

import json
import re
import sys
import tomllib

LOCK = "Cargo.lock"
SOURCES = "packaging/flatpak/cargo-sources.json"
VENDOR = "cargo/vendor/"
SKAERA = "https://github.com/Mars7x/Skaera"
CONFIG = """[source.vendored-sources]
directory = "cargo/vendor"

[source.crates-io]
replace-with = "vendored-sources"
"""


def skaera(source: str) -> tuple[list[dict], str]:
    """Skaera's sources, and what Cargo's config needs to use them."""
    pinned = re.fullmatch(rf"git\+{re.escape(SKAERA)}\?(tag|rev)=([^#]+)#([0-9a-f]{{40}})", source)
    if not pinned:
        sys.exit(f"{source} isn't handled: only a tag or a commit of {SKAERA} is")
    kind, name, commit = pinned.groups()
    tag = {"tag": name} if kind == "tag" else {}
    sources = [
        {"type": "git", "url": SKAERA, **tag, "commit": commit, "dest": "cargo/skaera"},
        # Cargo takes a folder of crates, each with a checksum file: the ones
        # Skaera vendors join its own.
        {
            "type": "shell",
            "dest": "cargo/skaera",
            "commands": [
                "mv vendor/* crates/",
                "for crate in crates/*/; do echo '{\"package\":null,\"files\":{}}'"
                " > \"$crate/.cargo-checksum.json\"; done",
            ],
        },
    ]
    config = f"""
[source."git+{SKAERA}?{kind}={name}"]
git = "{SKAERA}"
{kind} = "{name}"
replace-with = "skaera"

[source.skaera]
directory = "cargo/skaera/crates"
"""
    return sources, config


def main() -> None:
    with open(LOCK, "rb") as lock:
        packages = tomllib.load(lock)["package"]
    wanted = {}
    git = set()
    for package in packages:
        source = package.get("source", "")
        if source.startswith("registry+"):
            key = f"{package['name']}-{package['version']}"
            wanted[key] = (package["name"], package["checksum"])
        elif source:
            git.add(source)
    if len(git) != 1:
        sys.exit(f"Cargo.lock should have one version of Skaera, not {sorted(git)}")
    toolkit, toolkit_config = skaera(git.pop())

    with open(SOURCES) as file:
        entries = json.load(file)
    present = {}
    for entry in entries:
        dest = entry.get("dest", "")
        if dest.startswith(VENDOR):
            present.setdefault(dest[len(VENDOR):], []).append(entry)

    out = []
    for key in sorted(wanted):
        if key in present:
            out += present[key]
            continue
        name, sha = wanted[key]
        out.append({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{name}/{key}.crate",
            "sha256": sha,
            "dest": f"{VENDOR}{key}",
        })
        out.append({
            "type": "inline",
            "contents": json.dumps({"package": sha, "files": {}}),
            "dest": f"{VENDOR}{key}",
            "dest-filename": ".cargo-checksum.json",
        })

    out += toolkit
    out.append({
        "type": "inline",
        "contents": CONFIG + toolkit_config,
        "dest": "cargo",
        "dest-filename": "config",
    })

    with open(SOURCES, "w") as file:
        json.dump(out, file, indent=4)
        file.write("\n")
    print("added:", ", ".join(sorted(set(wanted) - set(present))) or "nothing")
    print("removed:", ", ".join(sorted(set(present) - set(wanted))) or "nothing")


if __name__ == "__main__":
    main()
