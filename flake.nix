{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    esp-dev = {
      url = "gitlab:999eagle/esp-dev-flake?host=git.catgirl.cloud";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.flake-utils.follows = "flake-utils";
    };
  };

  outputs = {
    self,
    nixpkgs,
    rust-overlay,
    flake-utils,
    esp-dev,
  }:
    flake-utils.lib.eachDefaultSystem (system: let
      pkgs = import nixpkgs {
        inherit system;
        overlays = [
          (import rust-overlay)
          esp-dev.overlays.default
        ];
      };
      rust-toolchain = pkgs.rust-bin.selectLatestNightlyWith (toolchain:
        toolchain.default.override {
          extensions = ["rust-src"];
        });
    in {
      devShells.default = let
        shell = esp-dev.lib.mkDevShell {
          inherit pkgs;
          mcu = "esp32c6";
          useFHS = false;
          # esp-idf-sys currently doesn't support v5.3+
          idfVersion = "v5.2.2";
          idfSrcHash = "sha256-+GNsDKEONcGubYqOYp1OhOwrGQZNg8KmKpbjT9Dp6tc=";
        };
      in
        shell.overrideAttrs (old: {
          buildInputs =
            old.buildInputs
            ++ [rust-toolchain]
            ++ (with pkgs; [
              solvespace
              super-slicer-latest

              # dev stuff
              pkg-config
              cairo
              dbus
              gobject-introspection
              libsoup_3
              pango
              webkitgtk_4_1
              xdotool
            ]);
          shellHook =
            old.shellHook
            + ''
              rm -rf ./visor/.embuild
              ln -sf ../.embuild ./visor/.embuild
            '';
        });
    });
}
