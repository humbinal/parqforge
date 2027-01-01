"""Validate one Actions run and assemble the files for a GitHub release."""

import argparse
import gzip
import hashlib
import io
from pathlib import Path
import re
import shutil
import tarfile
import zipfile


def packages(tag):
    for arch in ("x86_64", "aarch64"):
        for platform in ("linux-{}-gnu", "linux-{}-musl", "macos-{}"):
            target = platform.format(arch)
            yield target, f"parqforge-cli-{tag}-{target}.tar.gz"
        for ext in ("msi", "zip"):
            yield f"windows-{arch}", f"ParqForge-{tag}-windows-{arch}.{ext}"


def check_cli(path, platform):
    # Read the whole gzip stream to verify its CRC, without extracting any paths.
    with tarfile.open(fileobj=io.BytesIO(gzip.decompress(path.read_bytes()))) as archive:
        if archive.getnames() != ["pqx"]:
            raise ValueError(f"{path}: expected only pqx at the archive root")
        member = archive.getmember("pqx")
        if not member.isfile() or not member.mode & 0o111:
            raise ValueError(f"{path}: pqx must be a regular executable")
        binary = archive.extractfile(member).read()

    arm = "aarch64" in platform
    if platform.startswith("linux-"):
        # ELF64 little-endian, e_machine = EM_AARCH64 or EM_X86_64.
        valid = binary.startswith(b"\x7fELF\x02\x01") and int.from_bytes(
            binary[18:20], "little"
        ) == (183 if arm else 62)
    else:
        # Thin 64-bit Mach-O, cputype = CPU_TYPE_ARM64 or CPU_TYPE_X86_64.
        valid = binary.startswith(b"\xcf\xfa\xed\xfe") and int.from_bytes(
            binary[4:8], "little"
        ) == (0x0100000C if arm else 0x01000007)
    if not valid:
        raise ValueError(f"{path}: pqx does not match {platform}")


def check_windows(path, platform):
    if path.suffix == ".msi":
        # Windows Installer already checked ProductVersion and platform in package.ps1.
        with path.open("rb") as package:
            if package.read(8) != bytes.fromhex("D0 CF 11 E0 A1 B1 1A E1"):
                raise ValueError(f"{path}: invalid MSI container")
        return

    with zipfile.ZipFile(path) as archive:
        if sorted(archive.namelist()) != ["ParqForge.exe", "bin/pqx.exe"]:
            raise ValueError(f"{path}: unexpected portable ZIP layout")
        for name in archive.namelist():
            binary = archive.read(name)  # also checks the ZIP entry CRC
            offset = int.from_bytes(binary[60:64], "little")
            machine = b"\x64\xaa" if platform.endswith("aarch64") else b"\x64\x86"
            if not binary.startswith(b"MZ") or not binary.startswith(b"PE\0\0" + machine, offset):
                raise ValueError(f"{path}: {name} does not match {platform}")


def assemble(tag, builds, dist):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError(f"Invalid release tag: {tag}")

    expected = {builds / f"build-{target}" / name: target for target, name in packages(tag)}
    actual = {p for p in builds.rglob("*") if not p.is_dir()}
    if actual != expected.keys():
        missing = sorted(map(str, expected.keys() - actual))
        extra = sorted(map(str, actual - expected.keys()))
        raise ValueError(f"Missing files: {missing}\nUnexpected files: {extra}")

    for path, platform in expected.items():
        if not path.is_file() or path.is_symlink() or not path.stat().st_size:
            raise ValueError(f"{path}: expected a non-empty regular file")
        if platform.startswith("windows-"):
            check_windows(path, platform)
        else:
            check_cli(path, platform)

    # Fail on a stale output directory. Only validated files belong in the manifest.
    dist.mkdir()
    with (dist / "SHA256SUMS.txt").open("w", encoding="ascii", newline="\n") as manifest:
        for path in sorted(expected, key=lambda p: p.name):
            dest = shutil.copyfile(path, dist / path.name)
            with dest.open("rb") as package:
                digest = hashlib.file_digest(package, "sha256").hexdigest()
            manifest.write(f"{digest}  {path.name}\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("builds", type=Path)
    parser.add_argument("dist", type=Path)
    args = parser.parse_args()
    assemble(args.tag, args.builds, args.dist)
