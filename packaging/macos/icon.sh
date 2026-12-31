#!/bin/sh
# Rebuilds Ember.icns from ember.svg. Needs macOS 13 or newer.
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/Ember.iconset"
sips -s format png ember.svg --out "$work/full.png" >/dev/null
for size in 16 32 128 256 512; do
    double=$((size * 2))
    sips -z $size $size "$work/full.png" --out "$work/Ember.iconset/icon_${size}x${size}.png" >/dev/null
    sips -z $double $double "$work/full.png" --out "$work/Ember.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$work/Ember.iconset" -o Ember.icns
