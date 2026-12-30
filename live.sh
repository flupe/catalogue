#!/bin/sh
# Restarts the site when a file is saved, then reloads the open pages. Only changes in the
# Rust code need a new build.
#
#     ./live.sh                               the made-up catalogue, as ~lucas
#     ./live.sh --viewer lucas --db dev.db    any other options

cd "$(dirname "$0")" || exit
[ $# -gt 0 ] || set -- --viewer lucas

exec watchexec --restart \
  --watch src \
  --watch static \
  --watch Cargo.toml \
  -- cargo run -- --livereload "$@"
