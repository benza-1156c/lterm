#!/usr/bin/env bash
# Cut a new release: bump the version, commit and create an annotated tag.
#
#   ./scripts/release.sh 0.2.0
#   git push && git push --tags
#
# Pushing the tag triggers .github/workflows/release.yml, which builds the
# binaries for every supported OS plus the Arch package and attaches them to
# a GitHub Release.
set -euo pipefail
cd "$(dirname "$0")/.."

version="${1:-}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "usage: $0 <major.minor.patch>   e.g. $0 0.2.0" >&2
    exit 1
fi

if [[ -n "$(git status --porcelain)" ]]; then
    echo "error: working tree is dirty, commit or stash your changes first" >&2
    exit 1
fi

if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
    echo "error: tag v$version already exists" >&2
    exit 1
fi

# Cargo.toml package version (the first `version =` line).
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
sed -i "s/^pkgver=.*/pkgver=$version/" packaging/arch/PKGBUILD packaging/aur/PKGBUILD

# Refresh Cargo.lock without building.
cargo check -q

# Regenerate the AUR metadata so it matches the new version.
( cd packaging/aur && makepkg --printsrcinfo > .SRCINFO )

git add Cargo.toml Cargo.lock packaging/arch/PKGBUILD packaging/aur/PKGBUILD packaging/aur/.SRCINFO
git commit -q -m "Release v$version"
git tag -a "v$version" -m "v$version"

echo "tagged v$version"
echo "push with: git push && git push --tags"
