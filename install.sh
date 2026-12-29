#!/bin/sh
# tinytype installer: downloads the latest prebuilt macOS binary from GitHub Releases.
#
#   curl -fsSL https://raw.githubusercontent.com/<owner>/tinytype/main/install.sh | sh
#
# Environment overrides:
#   TINYTYPE_REPO     GitHub repo (default: vipinbathaw/tinytype)
#   TINYTYPE_VERSION  release tag (default: latest)
#   TINYTYPE_BIN_DIR  install directory (default: ~/.local/bin)
set -eu

REPO="${TINYTYPE_REPO:-vipinbathaw/tinytype}"
VERSION="${TINYTYPE_VERSION:-latest}"
BIN_DIR="${TINYTYPE_BIN_DIR:-$HOME/.local/bin}"

err() {
    echo "tinytype install: $*" >&2
    exit 1
}

for tool in uname mkdir tar curl; do
    command -v "$tool" >/dev/null 2>&1 || err "missing required command: $tool"
done

os=$(uname -s)
arch=$(uname -m)
case "$os:$arch" in
    Darwin:arm64) target="aarch64-apple-darwin" ;;
    Darwin:x86_64) target="x86_64-apple-darwin" ;;
    *)
        echo "tinytype install: prebuilt binaries are only published for macOS (Apple Silicon and Intel)." >&2
        echo "Windows and Linux builds are currently untested; to build from source:" >&2
        echo "  git clone https://github.com/$REPO.git && cd tinytype && cargo install --path . --locked" >&2
        exit 1
        ;;
esac

if [ "$VERSION" = "latest" ]; then
    url="https://github.com/$REPO/releases/latest/download/tinytype-$target.tar.gz"
else
    url="https://github.com/$REPO/releases/download/$VERSION/tinytype-$target.tar.gz"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

echo "Downloading tinytype ($target, $VERSION) from $REPO..."
curl -fsSL --retry 3 "$url" -o "$tmp/tinytype.tar.gz" || err "download failed: $url"
tar -xzf "$tmp/tinytype.tar.gz" -C "$tmp" || err "could not unpack $url"
[ -f "$tmp/tinytype" ] || err "archive did not contain the tinytype binary"

mkdir -p "$BIN_DIR"
cp "$tmp/tinytype" "$BIN_DIR/tinytype"
chmod 755 "$BIN_DIR/tinytype"

echo "Installed $("$BIN_DIR/tinytype" --version) to $BIN_DIR/tinytype"

case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *)
        echo
        echo "$BIN_DIR is not on your PATH. Add it to your shell profile, for example:"
        echo "  echo 'export PATH=\"$BIN_DIR:\$PATH\"' >> ~/.zshrc"
        ;;
esac

cat <<'EOF'

Next steps:
  tinytype setup            # create config, download the English model, run diagnostics
  tinytype service install  # install tinytype.app, start at login, prompt for permissions
  # or run in the foreground: tinytype daemon
EOF
