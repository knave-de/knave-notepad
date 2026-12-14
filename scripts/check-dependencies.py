#!/usr/bin/env python3
"""Enforce Knave dependency pinning rules for CI, nightly, and stable releases."""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import tomllib

UI_CRATES = frozenset({"knave-ui", "knave-renderer", "knave-app"})
HEX_40_RE = re.compile(r"^[0-9a-f]{40}$")
STABLE_TAG_RE = re.compile(r"^v[0-9]+\.[0-9]+\.[0-9]+$")
STABLE_VERSION_RE = re.compile(r"^[0-9]+(?:\.[0-9]+){0,2}$")
GIT_SHA_SUFFIX_RE = re.compile(r"#([0-9a-f]{40})$")


def is_knave_crate(dep_name: str, spec: object) -> bool:
    pkg = spec.get("package", dep_name) if isinstance(spec, dict) else dep_name
    if pkg in UI_CRATES or pkg.startswith("knave-") or dep_name.startswith("knave-"):
        return True
    if isinstance(spec, dict):
        git_url = spec.get("git", "")
        if isinstance(git_url, str) and "github.com/knave-de/" in git_url:
            return True
    return False


def normalize_git_base(url: str) -> str:
    base = url.split("?", 1)[0].split("#", 1)[0].rstrip("/")
    if base.endswith(".git"):
        base = base[:-4]
    return base


def collect_dependencies(manifest: dict) -> list[tuple[str, str, object]]:
    deps: list[tuple[str, str, object]] = []
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for name, spec in manifest.get(section, {}).items():
            deps.append((section, name, spec))

    target_table = manifest.get("target", {})
    if isinstance(target_table, dict):
        for target_cfg, sections in target_table.items():
            if not isinstance(sections, dict):
                continue
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                for name, spec in sections.get(section, {}).items():
                    deps.append((f"target.{target_cfg}.{section}", name, spec))

    ws_deps = manifest.get("workspace", {}).get("dependencies", {})
    if isinstance(ws_deps, dict):
        for name, spec in ws_deps.items():
            deps.append(("workspace.dependencies", name, spec))
    return deps


def find_locked_packages(lock_data: dict, package_name: str) -> list[dict]:
    return [
        pkg
        for pkg in lock_data.get("package", [])
        if isinstance(pkg, dict) and pkg.get("name") == package_name
    ]


def validate_manifest(
    manifest: dict,
    lock_data: dict,
    channel: str,
    root_package_name: str | None = None,
) -> list[str]:
    errors: list[str] = []
    deps = collect_dependencies(manifest)

    for section, dep_name, spec in deps:
        if not is_knave_crate(dep_name, spec):
            continue

        if isinstance(spec, str):
            spec_dict: dict = {"version": spec}
        elif isinstance(spec, dict):
            spec_dict = spec
        else:
            errors.append(f"[{section}] {dep_name}: unsupported dependency format")
            continue

        pkg_name = spec_dict.get("package", dep_name)
        is_ui = pkg_name in UI_CRATES

        if spec_dict.get("workspace") is True:
            # Workspace members resolve their pin from [workspace.dependencies].
            continue

        if "path" in spec_dict:
            errors.append(
                f"[{section}] {pkg_name}: local path dependencies are forbidden"
            )
            continue

        if "branch" in spec_dict:
            errors.append(
                f"[{section}] {pkg_name}: moving branch dependencies are forbidden"
            )
            continue

        locked = find_locked_packages(lock_data, pkg_name)
        if not locked:
            errors.append(f"[{section}] {pkg_name}: missing entry in Cargo.lock")
            continue

        if "git" in spec_dict:
            git_url = spec_dict["git"]
            rev = spec_dict.get("rev")
            tag = spec_dict.get("tag")

            if not rev and not tag:
                errors.append(
                    f"[{section}] {pkg_name}: git dependency must specify rev or tag"
                )
                continue

            if rev is not None:
                if not isinstance(rev, str) or not HEX_40_RE.fullmatch(rev):
                    errors.append(
                        f"[{section}] {pkg_name}: rev {rev!r} must be a full 40-char lowercase SHA"
                    )
                    continue

            if tag is not None and (not isinstance(tag, str) or not tag.strip()):
                errors.append(f"[{section}] {pkg_name}: tag must not be empty")
                continue

            if channel == "stable":
                if is_ui:
                    errors.append(
                        f"[{section}] {pkg_name}: stable release requires crates.io version, not git"
                    )
                    continue
                if rev is not None or not isinstance(tag, str) or not STABLE_TAG_RE.fullmatch(tag):
                    errors.append(
                        f"[{section}] {pkg_name}: stable release requires an immutable vX.Y.Z Git tag (got tag={tag!r}, rev={rev!r})"
                    )
                    continue

            expected_base = normalize_git_base(str(git_url))
            matched_lock = False
            for entry in locked:
                source = entry.get("source", "")
                if not isinstance(source, str) or not source.startswith("git+"):
                    continue
                lock_base = normalize_git_base(source[4:])
                sha_match = GIT_SHA_SUFFIX_RE.search(source)
                if lock_base == expected_base and sha_match:
                    if rev is not None and sha_match.group(1) != rev:
                        continue
                    matched_lock = True
                    break
            if not matched_lock:
                errors.append(
                    f"[{section}] {pkg_name}: Cargo.lock does not pin git source {git_url!r} to a 40-char commit SHA"
                )
        else:
            version = spec_dict.get("version")
            if not isinstance(version, str) or not version.strip():
                errors.append(
                    f"[{section}] {pkg_name}: registry dependency must specify a version"
                )
                continue
            if channel == "stable" and (
                "-" in version or "*" in version or not STABLE_VERSION_RE.search(version)
            ):
                errors.append(
                    f"[{section}] {pkg_name}: stable release requires an official non-prerelease version, got {version!r}"
                )
                continue
            if not any(
                isinstance(entry.get("source"), str)
                and entry["source"].startswith("registry+https://github.com/rust-lang/crates.io-index")
                for entry in locked
            ):
                errors.append(
                    f"[{section}] {pkg_name}: Cargo.lock does not resolve {pkg_name} from crates.io"
                )

    for entry in lock_data.get("package", []):
        if not isinstance(entry, dict):
            continue
        name = entry.get("name")
        if not isinstance(name, str) or name == root_package_name:
            continue
        if (name in UI_CRATES or name.startswith("knave-")) and "source" not in entry:
            errors.append(
                f"Cargo.lock package {name!r} has no external source (path dependencies are forbidden)"
            )

    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--channel",
        choices=("ci", "nightly", "stable"),
        required=True,
        help="Release/check channel rules to enforce",
    )
    parser.add_argument(
        "--manifest",
        type=pathlib.Path,
        default=pathlib.Path("Cargo.toml"),
        help="Path to Cargo.toml",
    )
    parser.add_argument(
        "--lockfile",
        type=pathlib.Path,
        default=pathlib.Path("Cargo.lock"),
        help="Path to Cargo.lock",
    )
    args = parser.parse_args(argv)

    with args.manifest.open("rb") as f:
        manifest = tomllib.load(f)
    with args.lockfile.open("rb") as f:
        lock_data = tomllib.load(f)

    root_name = manifest.get("package", {}).get("name")
    errors = validate_manifest(manifest, lock_data, args.channel, root_name)
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1

    print(f"Dependency policy passed ({args.channel} channel).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
