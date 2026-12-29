#!/bin/sh
# Build the macOS release tarballs locally (Apple Silicon + Intel) and upload
# them to the GitHub Release for the current tag.
#
# Usage: scripts/release.sh [version]
#   version defaults to `version` in Cargo.toml; the tag is v<version>.
#
# Requires: rustup/cargo, gh (authenticated with repo scope), a macOS host.
set -eu

cd "$(dirname "$0")/.."

REPO="${TINYTYPE_REPO:-vipinbathaw/tinytype}"
VERSION="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
TAG="v$VERSION"
HEAD_SHA=$(git rev-parse HEAD)
TAG_SHA=$(git rev-parse -q --verify "refs/tags/$TAG^{commit}" 2>/dev/null || true)

if [ "$TAG_SHA" != "$HEAD_SHA" ]; then
    echo "scripts/release.sh: tag $TAG must exist and point at HEAD ($HEAD_SHA)." >&2
    echo "Create or move it, then push it:" >&2
    echo "  git tag -f -a $TAG -m \"tinytype $TAG\" && git push --force origin $TAG" >&2
    exit 1
fi

if command -v rustup >/dev/null 2>&1; then
    rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
fi

mkdir -p dist
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    echo "Building $target..."
    cargo build --release --locked --target "$target"
    tar -czf "dist/tinytype-$target.tar.gz" -C "target/$target/release" tinytype
done

echo "Artifacts:"
ls -lh dist/tinytype-*.tar.gz
shasum -a 256 dist/tinytype-*.tar.gz

if gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1; then
    gh release upload "$TAG" dist/tinytype-*.tar.gz --repo "$REPO" --clobber
else
    gh release create "$TAG" dist/tinytype-*.tar.gz \
        --repo "$REPO" --verify-tag --title "$TAG" --generate-notes
fi

gh release view "$TAG" --repo "$REPO" --json url,assets \
    --jq '{url: .url, assets: [.assets[].name]}'
