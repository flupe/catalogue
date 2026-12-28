{
  lib,
  pkg-config,
  rustPlatform,
  sqlite,
}:

let
  cargo = lib.importTOML ../Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = cargo.package.name;
  inherit (cargo.package) version;

  # Nothing is rebuilt when the other files change.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.lock
      ../Cargo.toml
      ../migrations
      ../src
      ../static
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  # Nixpkgs always uses its own SQLite, rather than the one included in `rusqlite`.
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ sqlite ];

  meta = {
    inherit (cargo.package) description;
    mainProgram = "catalogue";
    platforms = lib.platforms.linux;
  };
}
