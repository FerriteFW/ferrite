#!/bin/sh
# Builds the release workflow's container, ferrite-ci (.forgejo/ci-image/Dockerfile), on a machine with Docker.
#   tools/ci-image.sh            build, print the tag
#   tools/ci-image.sh --tag      print the tag only (what .forgejo/workflows/release.yml must name)
#   tools/ci-image.sh --save F   build, then write it to F (docker save | gzip), to load on the runner host:
#                                gunzip -c F | docker load
# The tag is the hash of the Dockerfile and rust-toolchain.toml, so a toolchain bump makes a new image and the
# workflow's tag must change with it (tools/tests/test_ci_image.py checks they match).
set -e
cd "$(dirname "$0")/.."
tag=$(cat .forgejo/ci-image/Dockerfile rust-toolchain.toml | sha256sum | cut -c1-12)
img="ferrite-ci:$tag"
[ "$1" = "--tag" ] && { echo "$img"; exit 0; }
ctx=$(mktemp -d)
trap 'rm -rf "$ctx"' EXIT
cp .forgejo/ci-image/Dockerfile rust-toolchain.toml "$ctx/"
docker build -t "$img" "$ctx"
if [ "$1" = "--save" ]; then
  docker save "$img" | gzip -1 > "$2"
  echo "wrote $2"
fi
echo "$img"
