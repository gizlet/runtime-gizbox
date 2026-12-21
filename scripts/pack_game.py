#!/usr/bin/env python3
"""Packages a standalone .gbx game file into a Gizlet OS Schema 3 runner-based app .gzl.

The resulting .gzl contains ZERO compiled executables — only manifest.json (pointing
`runner = "github.com/gizlet/runtime-gizbox"` and `entry = "game.gbx"`), `game.gbx`,
optional icon, and CHECKSUMS!
"""

import argparse
import hashlib
import json
from pathlib import Path
import sys
import zipfile


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description="Pack a .gbx game into a Schema 3 Gizlet runner app .gzl")
    parser.add_argument("--gbx", required=True, type=Path, help="Path to cooked game.gbx")
    parser.add_argument("--id", required=True, help="Reverse-DNS app ID (e.g. io.gizlet.little-hunter)")
    parser.add_argument("--name", required=True, help="English display name")
    parser.add_argument("--name-zh", default=None, help="zh-CN display name")
    parser.add_argument("--version", default="0.2.0")
    parser.add_argument("--description", default="A 2.5D game powered by Gizbox Runtime.")
    parser.add_argument("--description-zh", default=None)
    parser.add_argument("--color", default="#2D8C78")
    parser.add_argument("--runner", default="github.com/gizlet/runtime-gizbox")
    parser.add_argument("--icon", type=Path, default=None)
    parser.add_argument("--out-dir", type=Path, default=Path("dist"))
    args = parser.parse_args()

    if not args.gbx.is_file():
        sys.exit(f"missing .gbx file: {args.gbx}")

    manifest = {
        "schema": 3,
        "kind": "app",
        "id": args.id,
        "name": args.name,
        "version": args.version,
        "category": "game",
        "platform": "native",
        "description": args.description,
        "color": args.color,
        "runtime": 1,
        "target": "aarch64-unknown-linux-gnu",
        "tier": "lite",
        "runner": args.runner,
        "entry": "game.gbx",
    }
    if args.name_zh:
        manifest["names"] = {"zh-CN": args.name_zh}
    if args.description_zh:
        manifest["descriptions"] = {"zh-CN": args.description_zh}

    files = {}
    if args.icon and args.icon.is_file():
        icon_name = f"icon{args.icon.suffix}"
        manifest["icon"] = icon_name
        files[icon_name] = args.icon.read_bytes()

    files["manifest.json"] = (json.dumps(manifest, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    files["game.gbx"] = args.gbx.read_bytes()

    args.out_dir.mkdir(parents=True, exist_ok=True)
    out = args.out_dir / f"{args.id}-{args.version}-aarch64-unknown-linux-gnu-lite.gzl"

    checksums = []
    with zipfile.ZipFile(out, "w", zipfile.ZIP_STORED, allowZip64=False) as zf:
        for rel in sorted(files.keys()):
            data = files[rel]
            checksums.append(f"{sha256_bytes(data)}  {rel}\n")
            info = zipfile.ZipInfo(rel, date_time=(1980, 1, 1, 0, 0, 0))
            info.external_attr = (0o100644 & 0xFFFF) << 16
            info.create_system = 3
            zf.writestr(info, data, compress_type=zipfile.ZIP_STORED)
        chk_bytes = "".join(checksums).encode("utf-8")
        chk_info = zipfile.ZipInfo("CHECKSUMS", date_time=(1980, 1, 1, 0, 0, 0))
        chk_info.external_attr = (0o100644 & 0xFFFF) << 16
        chk_info.create_system = 3
        zf.writestr(chk_info, chk_bytes, compress_type=zipfile.ZIP_STORED)

    print(f"Packed runner-based game .gzl: {out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
