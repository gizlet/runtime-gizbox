#!/usr/bin/env bash
# CI build, test, ELF audit, and Schema 3 runtime .gzl packaging script (ubuntu-24.04-arm).
set -euo pipefail

project=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project"

target_dir="${CARGO_TARGET_DIR:-$project/target}"
musl_target="aarch64-unknown-linux-musl"

echo "==> 1. Running workspace release tests"
cargo test --locked --workspace --release

echo "==> 2. Building gizbox (ARM64 GNU release)"
cargo build --locked --release -p gizbox-app --bin gizbox

echo "==> 3. Building gizbox-launch (static ARM64 musl release)"
RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C target-feature=+crt-static" \
    cargo build --locked --release --target "$musl_target" -p gizbox-launch --bin gizbox-launch

gizbox_src="$target_dir/release/gizbox"
launch_src="$target_dir/$musl_target/release/gizbox-launch"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

gizbox_bin="$work/gizbox"
launch_bin="$work/gizbox-launch"
cp "$gizbox_src" "$gizbox_bin"
cp "$launch_src" "$launch_bin"
chmod 0755 "$gizbox_bin" "$launch_bin"

echo "==> 4. Stripping and auditing ELF binaries"
if command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "$gizbox_bin" || strip "$gizbox_bin"
    strip --strip-unneeded "$launch_bin" || strip "$launch_bin"
fi

if command -v readelf >/dev/null 2>&1; then
    if readelf -lW "$launch_bin" | grep -q 'INTERP'; then
        echo "ERROR: gizbox-launch has a PT_INTERP program header!" >&2
        exit 1
    fi
    needed=$(readelf -dW "$gizbox_bin" | sed -n 's/.*(NEEDED).*Shared library: \[\(.*\)\]/\1/p')
    echo "gizbox DT_NEEDED:"
    printf '  %s\n' $needed
    for lib in $needed; do
        case "$lib" in
            libc.so.6|libm.so.6|libgcc_s.so.1|libdl.so.2|libpthread.so.0|librt.so.1|ld-linux-aarch64.so.1)
                ;;
            *)
                echo "ERROR: gizbox links unexpected shared library: $lib" >&2
                exit 1
                ;;
        esac
    done
    if readelf -dW "$gizbox_bin" | grep -qE '\((RPATH|RUNPATH)\)'; then
        echo "ERROR: gizbox contains unexpected RPATH/RUNPATH!" >&2
        exit 1
    fi
fi

echo "==> 5. Packaging Schema 3 runtime .gzl"
rm -rf "$project/dist"
python3 scripts/pack.py \
    --gizbox-bin "$gizbox_bin" \
    --launch-bin "$launch_bin" \
    --out-dir "$project/dist"

gzls=("$project"/dist/io.gizlet.runtime-gizbox-*.gzl)
if [ "${#gzls[@]}" -ne 1 ] || [ ! -f "${gzls[0]}" ]; then
    echo "ERROR: expected exactly one .gzl package in $project/dist" >&2
    exit 1
fi

echo "==> 6. Verifying packaged .gzl and packaging test suite"
python3 scripts/test_packaging.py --gzl "${gzls[0]}"

ls -lh "${gzls[0]}"
