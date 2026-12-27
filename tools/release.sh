#!/bin/sh
# Builds dist/ for publishing. Rust writes the folder of every package into the app, for its crash messages;
# this shortens them so that a published build does not name the folders of the machine it was built on.
set -eu
cd "$(dirname "$0")/.."
packages=${CARGO_HOME:-$HOME/.cargo}
RUSTFLAGS="--remap-path-prefix=$packages=cargo --remap-path-prefix=$PWD=pocketmesh" trunk build --release --locked
if grep --quiet --recursive --text --fixed-strings -e "$packages" -e "$PWD" -e "$HOME" dist; then
  echo "dist/ still names a local folder" >&2
  exit 1
fi
