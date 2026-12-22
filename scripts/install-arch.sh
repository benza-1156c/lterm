#!/usr/bin/env bash
# Build lterm, publish it to a local pacman repository and install it.
#
#   ./scripts/install-arch.sh
#
# Afterwards the usual pacman commands work:
#
#   pacman -S lterm     (reinstall/upgrade from the local repo)
#   pacman -R lterm     (uninstall)
#
# The repo is registered once in /etc/pacman.conf as [lterm]; the script asks
# for your sudo password only for that edit and the install step.
set -euo pipefail
cd "$(dirname "$0")/.."

repo_dir="$PWD/packaging/repo"
mkdir -p "$repo_dir"

# 1. Build the package. rustup toolchains are not pacman packages.
if command -v rustup >/dev/null 2>&1; then
    makepkg_flags=(--nodeps)
else
    makepkg_flags=()
fi
( cd packaging/arch && makepkg -f --noconfirm "${makepkg_flags[@]}" )

# 2. Refresh the local repo database.
rm -f "$repo_dir"/lterm-*.pkg.tar.zst
cp packaging/arch/lterm-*.pkg.tar.zst "$repo_dir/"
repo-add -q "$repo_dir/lterm.db.tar.gz" "$repo_dir"/lterm-*.pkg.tar.zst

# 3. Register the repo once.
if ! grep -q '^\[lterm\]' /etc/pacman.conf; then
    echo "Adding [lterm] to /etc/pacman.conf (sudo password required)"
    printf '\n[lterm]\nSigLevel = Optional TrustAll\nServer = file://%s\n' "$repo_dir" \
        | sudo tee -a /etc/pacman.conf >/dev/null
fi

# 4. Install from the repo.
sudo pacman -Sy --noconfirm lterm
echo
echo "installed: $(pacman -Q lterm)"
