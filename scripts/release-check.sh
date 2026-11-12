#!/bin/sh
# fails unless the pushed tag is v<version from [workspace.package]>, so a
# release never ships binaries that report a version other than their tag.
# usage: scripts/release-check.sh v0.1.0
set -eu

tag="${1:-}"
if [ -z "$tag" ]; then
    echo "usage: release-check.sh <tag>" >&2
    exit 2
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(awk '
    /^\[workspace\.package\]/ { inpkg = 1; next }
    /^\[/ { inpkg = 0 }
    inpkg && /^version *=/ { gsub(/[" ]/, ""); sub(/^version=/, ""); print; exit }
' "$root/Cargo.toml")"

if [ -z "$version" ]; then
    echo "no version under [workspace.package] in Cargo.toml" >&2
    exit 1
fi
if [ "$tag" != "v$version" ]; then
    echo "tag $tag does not match workspace version $version (want v$version)" >&2
    exit 1
fi
echo "tag $tag matches workspace version $version"
