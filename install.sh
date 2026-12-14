#!/bin/sh
# VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.
#
# Installs the versionloom command from a GitHub release, after checking it against the release's
# SHA256SUMS.txt:
#
#   curl -fsSL https://raw.githubusercontent.com/TheETR/VersionLoom/main/install.sh | sh
#
# VERSIONLOOM_VERSION   a release tag like v1.0.0 (default: the latest release)
# VERSIONLOOM_DIR       where to put it (default: $PREFIX/bin on Termux, else ~/.local/bin)
set -eu

repo="TheETR/VersionLoom"
version="${VERSIONLOOM_VERSION:-latest}"
if [ -n "${VERSIONLOOM_DIR:-}" ]; then
  dir="$VERSIONLOOM_DIR"
elif [ -n "${TERMUX_VERSION:-}" ] && [ -n "${PREFIX:-}" ]; then
  dir="$PREFIX/bin"
else
  dir="$HOME/.local/bin"
fi

# On Termux (Android) a static Linux binary cannot look up host names, because Android has no
# /etc/resolv.conf, so VersionLoom is compiled there with Termux's own Rust instead.
if [ -n "${TERMUX_VERSION:-}" ]; then
  if ! command -v cargo > /dev/null 2>&1; then
    echo "versionloom: on Termux it is compiled with Rust; run pkg install rust, then this again" >&2
    exit 1
  fi
  tag=""
  if [ "$version" != latest ]; then tag="--tag $version"; fi
  echo "Compiling VersionLoom with cargo (a few minutes on a phone)"
  # shellcheck disable=SC2086
  cargo install --git "https://github.com/$repo" $tag --locked --root "${PREFIX}"
  echo "Installed $("$PREFIX/bin/versionloom" version) to $PREFIX/bin/versionloom"
  exit 0
fi

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  *) echo "versionloom: no ready-made binary for $(uname -s); install it with: cargo install --git https://github.com/$repo --locked" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x64 ;;
  aarch64 | arm64) arch=arm64 ;;
  *) echo "versionloom: no ready-made binary for $(uname -m); install it with: cargo install --git https://github.com/$repo --locked" >&2; exit 1 ;;
esac
name="versionloom-$os-$arch"
if [ "$version" = latest ]; then
  base="https://github.com/$repo/releases/latest/download"
else
  base="https://github.com/$repo/releases/download/$version"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo "Downloading $name ($version)"
curl -fsSL "$base/$name" -o "$tmp/$name"
curl -fsSL "$base/SHA256SUMS.txt" -o "$tmp/SHA256SUMS.txt"
want=$(grep " $name\$" "$tmp/SHA256SUMS.txt" | cut -d ' ' -f 1)
if command -v sha256sum > /dev/null 2>&1; then
  got=$(sha256sum "$tmp/$name" | cut -d ' ' -f 1)
else
  got=$(shasum -a 256 "$tmp/$name" | cut -d ' ' -f 1)
fi
if [ -z "$want" ] || [ "$want" != "$got" ]; then
  echo "versionloom: the download does not match SHA256SUMS.txt; nothing was installed" >&2
  exit 1
fi

mkdir -p "$dir"
install -m 755 "$tmp/$name" "$dir/versionloom" 2> /dev/null || { cp "$tmp/$name" "$dir/versionloom" && chmod 755 "$dir/versionloom"; }
echo "Installed $("$dir/versionloom" version) to $dir/versionloom"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "Add $dir to your PATH to run it as versionloom." ;;
esac
