{
  description = "Oxigram — lightweight native Telegram desktop client in Rust & Slint";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachSystem [ "x86_64-linux" "aarch64-linux" ] (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
        runtimeLibs = with pkgs; [
          alsa-lib
          dbus
          fontconfig
          freetype
          fribidi
          glib
          gst_all_1.gst-plugins-base
          gst_all_1.gstreamer
          gtk3
          libGL
          libayatana-appindicator
          libxkbcommon
          mesa
          openssl
          wayland
          xorg.libX11
          xorg.libxcb
        ];
      in
      {
        packages.default = pkgs.rustPlatform.buildRustPackage {
          pname = "oxigram";
          version = (pkgs.lib.importTOML ./native/Cargo.toml).package.version;
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = with pkgs; [
            makeWrapper
            pkg-config
          ];

          buildInputs = runtimeLibs;

          buildAndTestSubdir = "native";
          cargoBuildFlags = [ "-p" "oxigram-native" "--features" "gstreamer" ];
          doCheck = false;

          postInstall = ''
            mkdir -p $out/share/applications $out/share/icons/hicolor/128x128/apps
            cp native/icons/128x128.png $out/share/icons/hicolor/128x128/apps/oxigram.png
            cat > $out/share/applications/oxigram.desktop <<EOF
            [Desktop Entry]
            Name=Oxigram
            Comment=Fast native Telegram desktop client
            Exec=$out/bin/oxigram-native
            Icon=oxigram
            Terminal=false
            Type=Application
            Categories=Network;InstantMessaging;Chat;
            EOF
          '';

          postFixup = ''
            wrapProgram $out/bin/oxigram-native \
              --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath runtimeLibs}
          '';

          meta = with pkgs.lib; {
            description = "Native Telegram desktop client in Rust & Slint (~8 MB RAM)";
            homepage = "https://github.com/Timon2306/oxigram";
            license = licenses.mit;
            mainProgram = "oxigram-native";
            platforms = [ "x86_64-linux" "aarch64-linux" ];
          };
        };

        apps.default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/oxigram-native";
        };

        devShells.default = pkgs.mkShell {
          nativeBuildInputs = with pkgs; [
            cargo
            pkg-config
            rustc
          ];
          buildInputs = runtimeLibs;
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
        };
      });
}
