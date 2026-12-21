#!/usr/bin/env python3
"""Unit and end-to-end verification tests for runtime-gizbox Schema 3 packaging."""

import argparse
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import unittest

SCRIPTS_DIR = Path(__file__).resolve().parent
PROJECT_ROOT = SCRIPTS_DIR.parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from manifest import build_manifest, load_toml  # noqa: E402
from pack import build_gzl, verify_aarch64_elf_bytes, verify_gzl  # noqa: E402


def make_fake_aarch64_elf(static: bool = True) -> bytes:
    header = bytearray(64 + 56)
    header[0:4] = b"\x7fELF"
    header[4] = 2  # 64-bit
    header[5] = 1  # little-endian
    header[6] = 1
    struct.pack_into("<HH", header, 16, 3, 183)  # ET_DYN, EM_AARCH64
    struct.pack_into("<Q", header, 32, 64)  # e_phoff
    struct.pack_into("<HH", header, 54, 56, 1)  # e_phentsize, e_phnum
    p_type = 1 if static else 3  # PT_LOAD vs PT_INTERP
    struct.pack_into("<I", header, 64, p_type)
    return bytes(header)


class PackagingTests(unittest.TestCase):
    def test_gizlet_toml_schema3_manifest(self) -> None:
        toml_path = PROJECT_ROOT / "gizlet.toml"
        data = load_toml(toml_path.read_text(encoding="utf-8"))
        manifest, _ = build_manifest(data, toml_path)
        self.assertEqual(manifest["schema"], 3)
        self.assertEqual(manifest["kind"], "runtime")
        self.assertEqual(manifest["id"], "io.gizlet.runtime-gizbox")
        self.assertEqual(manifest["entry"], "bin/launch")
        self.assertEqual(manifest["rootfs"], "runtime.sqfs")
        self.assertEqual(manifest["runtime"], 1)

    def test_rejects_dynamic_launcher(self) -> None:
        with self.assertRaises(ValueError):
            verify_aarch64_elf_bytes(make_fake_aarch64_elf(static=False), "launch", require_static=True)
        verify_aarch64_elf_bytes(make_fake_aarch64_elf(static=True), "launch", require_static=True)

    def test_deterministic_gzl_roundtrip(self) -> None:
        with TemporaryDirectory() as tmp:
            t = Path(tmp)
            gizbox_bin = t / "gizbox"
            launch_bin = t / "launch"
            gizbox_bin.write_bytes(make_fake_aarch64_elf(static=False))
            launch_bin.write_bytes(make_fake_aarch64_elf(static=True))
            out1 = build_gzl(
                gizbox_bin=gizbox_bin,
                launch_bin=launch_bin,
                out_dir=t / "out1",
                gizlet_toml=PROJECT_ROOT / "gizlet.toml",
                license_path=PROJECT_ROOT / "LICENSE",
                notice_path=PROJECT_ROOT / "NOTICE.md",
                epoch=1700000000,
            )
            out2 = build_gzl(
                gizbox_bin=gizbox_bin,
                launch_bin=launch_bin,
                out_dir=t / "out2",
                gizlet_toml=PROJECT_ROOT / "gizlet.toml",
                license_path=PROJECT_ROOT / "LICENSE",
                notice_path=PROJECT_ROOT / "NOTICE.md",
                epoch=1700000000,
            )
            self.assertEqual(out1.read_bytes(), out2.read_bytes())


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--gzl", type=Path, default=None, help="Optional built .gzl to verify")
    args = parser.parse_args()

    if args.gzl is not None:
        gizlet = load_toml((PROJECT_ROOT / "gizlet.toml").read_text(encoding="utf-8"))
        manifest = verify_gzl(args.gzl, expected_gizlet=gizlet)
        print(f"Verified built .gzl: {args.gzl.name} ({manifest['id']} v{manifest['version']})")

    suite = unittest.defaultTestLoader.loadTestsFromTestCase(PackagingTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if not result.wasSuccessful():
        sys.exit(1)


if __name__ == "__main__":
    main()
