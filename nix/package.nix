{
  lib,
  pkg-config,
  pkgs,
  sqlite,
}:

let
  # Read from the lock file, so that this also works without flakes.
  crane =
    let
      inherit ((lib.importJSON ../flake.lock).nodes.crane) locked;
    in
    fetchTarball {
      url = "https://github.com/${locked.owner}/${locked.repo}/archive/${locked.rev}.tar.gz";
      sha256 = locked.narHash;
    };
  craneLib = import crane { inherit pkgs; };

  common = {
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
    strictDeps = true;

    # Nixpkgs always uses its own SQLite, rather than the one included in `rusqlite`.
    nativeBuildInputs = [ pkg-config ];
    buildInputs = [ sqlite ];
  };
in
craneLib.buildPackage (
  common
  // {
    # The libraries are compiled apart, and only again when `Cargo.lock` or
    # `Cargo.toml` changes.
    cargoArtifacts = craneLib.buildDepsOnly (
      common
      // {
        # By default, `cargo check` comes first, but nothing here uses its result.
        cargoCheckCommand = "true";
      }
    );

    meta = {
      inherit ((lib.importTOML ../Cargo.toml).package) description;
      mainProgram = "catalogue";
      platforms = lib.platforms.linux;
    };
  }
)
