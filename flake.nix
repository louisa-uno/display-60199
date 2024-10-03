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
      rust-platform = pkgs.makeRustPlatform {
        cargo = rust-toolchain;
        rustc = rust-toolchain;
      };
    in {
      packages.control = rust-platform.buildRustPackage rec {
        pname = "control";
        version = "0.1.0";

        src = pkgs.stdenv.mkDerivation {
          name = "source";
          src = builtins.filterSource (path: type: (type == "directory" && !(pkgs.lib.hasSuffix "visor" path) && !(pkgs.lib.hasSuffix "target" path)) || type == "regular") ./.;
          dontBuild = true;
          installPhase = ''
            cp -a . "$out"
          '';
        };
        sourceRoot = "${src.name}/control";
        cargoLock.lockFile = ./control/Cargo.lock;

        nativeBuildInputs = with pkgs; [
          pkg-config
          makeWrapper
        ];
        buildInputs = with pkgs; [
          dbus
          gobject-introspection
          libsoup_3
          pango
          webkitgtk_4_1
          xdotool
        ];
        postInstall = ''
          wrapProgram $out/bin/control \
            --prefix XDG_DATA_DIRS : "${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}"
        '';
      };
      devShells.default = let
        shell = esp-dev.lib.mkDevShell {
          inherit pkgs;
          mcu = "esp32c6";
          useFHS = false;
          # esp-idf-sys currently doesn't support v5.3+
          idfVersion = "v5.2.2";
          idfSrcHash = "sha256-+GNsDKEONcGubYqOYp1OhOwrGQZNg8KmKpbjT9Dp6tc=";

          shellArgs = {
            nativeBuildInputs =
              [rust-toolchain]
              ++ (with pkgs; [
                solvespace
                super-slicer-latest
              ]);
            inputsFrom = [self.packages.${system}.control];
            # font size issues in nixos+wayland, see https://github.com/tauri-apps/tauri/issues/7354 for the xdg_data_dirs solution below
            shellHook = ''
              if [ -e .embuild ]; then
                rm -rf ./visor/.embuild
                ln -sf ../.embuild ./visor/.embuild
              fi

              export XDG_DATA_DIRS="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:$XDG_DATA_DIRS"
            '';
          };
        };
      in
        shell;
    });
}
