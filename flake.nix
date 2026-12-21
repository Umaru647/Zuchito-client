{
  description = "Zuchito Client pour NixOS";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        config.allowUnfree = true;
      };

      zuchito = pkgs.callPackage ./nix/package.nix { };
    in
    {
      packages.${system} = {
        inherit zuchito;
        default = zuchito;
      };

      apps.${system}.default = {
        type = "app";
        program = "${zuchito}/bin/zuchito";
      };

      overlays.default = final: prev: {
        zuchito = final.callPackage ./nix/package.nix { };
      };
    };
}
