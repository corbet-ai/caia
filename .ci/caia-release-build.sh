#!/usr/bin/env bash
# The files of a caia release, made by the release run (`cidr release build`; the tests ran on the
# commit): one deterministic source tarball of the crate (entry timestamps pinned to the commit),
# since a library ships no binary. The version and the output directory come from the release run.
set -euo pipefail
: "${CIDR_RELEASE_DIR:?run by cidr release build}"
: "${CIDR_RELEASE_VERSION:?run by cidr release build}"
root=$(git rev-parse --show-toplevel)
epoch=$(git -C "$root" log -1 --format=%ct)
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
mkdir "$work/src"
git -C "$root" archive HEAD | tar -x -C "$work/src"
export CARGO_TARGET_DIR="$work/target"

grep -q "^version = \"$CIDR_RELEASE_VERSION\"$" "$work/src/Cargo.toml" || { echo "Cargo.toml does not say version $CIDR_RELEASE_VERSION" >&2; exit 1; }
cd "$work/src"
cargo build --locked --release

out="$CIDR_RELEASE_DIR/caia-v${CIDR_RELEASE_VERSION}.tar.gz"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$epoch" -cf - . | gzip -9 -n > "$out"

listing=$(tar -tzf "$out")
for f in Cargo.toml src/lib.rs; do
  echo "$listing" | grep -qx "./$f\|$f" || { echo "release tarball is missing $f" >&2; exit 1; }
done
for f in "$work/src"/accounts/*.toml; do
  base=$(basename "$f")
  echo "$listing" | grep -qx "./accounts/$base\|accounts/$base" || { echo "release tarball is missing accounts/$base" >&2; exit 1; }
done
# A tarball must contain no absolute build path (the git archive + deterministic tar guarantees
# this); assert no entry is absolute or contains the build directory.
if tar -tzf "$out" | grep -q "^/"; then echo "release tarball has an absolute path entry" >&2; exit 1; fi
if tar -xzOf "$out" ./Cargo.toml 2>/dev/null | grep -q "$work"; then echo "a build path is left in the tarball" >&2; exit 1; fi
