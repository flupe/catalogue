{
  description = "A collaborative bookmark index";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
  # Used in `nix/package.nix`.
  inputs.crane.url = "github:ipetkov/crane";

  outputs =
    { self, nixpkgs, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: {
        default = pkgs.callPackage ./nix/package.nix { };
      });

      nixosModules.default = ./nix/module.nix;

      checks = forAllSystems (pkgs: {
        # In a virtual machine, with Kanidm: `nix flake check`
        login = pkgs.testers.runNixOSTest ./nix/test.nix;
      });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ self.packages.${pkgs.stdenv.hostPlatform.system}.default ];
          packages = with pkgs; [
            clippy
            rust-analyzer
            rustfmt
            watchexec
          ];
        };
      });

      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);
    };
}
