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
              at-spi2-atk
              atkmm
              cairo
              dbus
              gdk-pixbuf
              glib
              gobject-introspection
              gtk3
              harfbuzz
              libsoup_3
              openssl
              pango
              webkitgtk_4_1
              xdotool
            ]);
          shellHook =
            old.shellHook
            # font size issues in nixos+wayland, see https://github.com/tauri-apps/tauri/issues/7354 for the xdg_data_dirs solution below
            + ''

              if [ -e .embuild ]; then
                rm -rf ./visor/.embuild
                ln -sf ../.embuild ./visor/.embuild
              fi

              export XDG_DATA_DIRS="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:$XDG_DATA_DIRS"
            '';
        });
    });
}
