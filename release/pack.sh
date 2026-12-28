#!/usr/bin/env bash
# Packs dist/Immersive-Clothing-<version>.zip. The plugin in release/plugins is built beforehand from this source.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
zip="$root/dist/Immersive-Clothing-$(cat release/VERSION).zip"
(cd release && sha256sum -c SHA256SUMS)
rm -rf dist
mkdir dist
(cd release && zip -qr "$zip" plugins)
zip -q "$zip" README.md CHANGELOG.md LICENSE
unzip -l "$zip"
