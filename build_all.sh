######################################   Cross platform builder #######################################
# This script builds the ps-stats binary for Linux	x86_64, ARM64 and ARMv7 hard-float
# 	x86_64	-> Intel/AMD servers
#   ARM64	AWS Graviton, Raspberry Pi 64-bit
#   ARMv7 hard-float	Raspberry Pi 32-bit OS
#
#   all binaries will be copied to dist folder
#######################################################################################################

#!/usr/bin/env bash

set -euo pipefail

APP_NAME="ps-stats"
BUILD_DATE="$(date -u +'%Y-%m-%d %H:%M:%S UTC')"
DIST_DIR="dist"

mkdir -p "$DIST_DIR"

TARGETS=(
    "x86_64-unknown-linux-gnu.2.17"
    "aarch64-unknown-linux-gnu.2.17"
    "armv7-unknown-linux-gnueabihf.2.17"
)

for TARGET in "${TARGETS[@]}"; do

    echo
    echo "======================================"
    echo "Building $APP_NAME binary for $TARGET"
    echo "======================================"

    RUST_TARGET="${TARGET%%.*}"

    rustup target add "$RUST_TARGET"

    BUILD_DATE="$BUILD_DATE" \
    cargo zigbuild --release --locked \
        --bin "$APP_NAME" \
        --target "$TARGET"

    case "$RUST_TARGET" in
        x86_64-unknown-linux-gnu)
            PLATFORM="linux-amd64"
            ;;
        aarch64-unknown-linux-gnu)
            PLATFORM="linux-arm64"
            ;;
        armv7-unknown-linux-gnueabihf)
            PLATFORM="linux-arm32"
            ;;
        *)
            echo "Unsupported target: $RUST_TARGET"
            exit 1
            ;;
    esac

    OUTPUT="target/$RUST_TARGET/release/$APP_NAME"

    if [[ ! -f "$OUTPUT" ]]; then
        echo "ERROR: Build output not found: $OUTPUT"
        exit 1
    fi
    
    cp "$OUTPUT" "$DIST_DIR/$APP_NAME-$PLATFORM"
    chmod +x "$DIST_DIR/$APP_NAME-$PLATFORM"

    echo "Created: $DIST_DIR/$APP_NAME-$PLATFORM"

done

echo
echo "======================================"
echo "Generating SHA256 checksums for binary"
echo "======================================"

(
    cd "$DIST_DIR"
    sha256sum "$APP_NAME"-* > SHA256SUMS
)

echo
echo "Release artifacts:"
ls -lh "$DIST_DIR"