{
  description = "valerie: chat with your coding agents";

  # Same nixpkgs as the daily app, so nothing new is downloaded.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/78cc855faf4382e44b781c23bf9f456b924ef0e2";
  # package.nix: dependencies built once into their own derivation (buildDepsOnly).
  inputs.crane.url = "github:ipetkov/crane/95e62def851e9d650f0eab63cb4f59a3306e20bd";

  outputs = { self, nixpkgs, crane, ... }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      # gpui on Linux: Wayland/X11 windows, Vulkan drawing, fonts.
      gpuiLibs = with pkgs; [
        wayland libxkbcommon vulkan-loader fontconfig freetype
        libx11 libxcb libxcursor libxi libxrandr
      ];
      # The phone's faces: Geist for text, Maple Mono NF for code, and colour emoji; the app
      # loads these directories at startup (VALERIE_FONT_DIRS, desktop/src/fonts.rs).
      fonts = with pkgs; [ geist-font maple-mono.NF noto-fonts-color-emoji ];
      # the browser column's engine: CEF (nixpkgs cef-binary) laid out for cef-rs
      cef = pkgs.callPackage ./browser-host/cef.nix { };
      # the browser column's engine process (CEF), its own package and lock
      valerie-browser = pkgs.callPackage ./browser-host/package.nix { };
      app = pkgs.callPackage ./package.nix { inherit valerie-browser; craneLib = crane.mkLib pkgs; };
    in {
      # The installable app: bin/valerie with share/applications and icons, and the server.
      packages.x86_64-linux = {
        default = app.local;
        valerie = app.desktop;
        local = app.local;
        valerie-server = app.server;
        inherit valerie-browser;
      };
      # programs.valerie: the app, its config file, and valerie-server as a user service
      homeModules.default = import ./nix/hm-module.nix self;
      nixosModules.default = import ./nix/nixos-module.nix self;
      devShells.x86_64-linux.default = self.devShells.x86_64-linux.tools.overrideAttrs (_: {
        # Cargo source replacement applies the same GPUI changes as the packages.
        # Keep it scoped to this shell, away from the user's global Cargo settings.
        shellHook = ''
          export CARGO_HOME="''${XDG_CACHE_HOME:-$HOME/.cache}/valerie-cargo/${builtins.baseNameOf app.cargoVendorDir}"
          export VALERIE_CARGO_VENDOR="${app.cargoVendorDir}"
          mkdir -p "$CARGO_HOME"
          ln -sfn "${app.cargoVendorDir}/config.toml" "$CARGO_HOME/config.toml"
        '';
      });
      # Desktop launch and headless capture don't need the full Cargo vendor tree.
      devShells.x86_64-linux.tools = pkgs.mkShell {
        # sway, grim, wtype, wlrctl: scripts/shot's headless screen, screenshots, keys and clicks.
        packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer pkg-config sway grim wtype wlrctl ]
          ++ gpuiLibs ++ fonts;
        # scripts/vpointer.py: the held-open virtual pointer behind `scripts/shot click/hover/scroll`.
        nativeBuildInputs = [ (pkgs.python3.withPackages (p: [ p.pywayland ])) ];
        # Agent builds select this linker in scripts/build-host. Keep the daily toolchain unchanged.
        VALERIE_MOLD = "${pkgs.mold}/bin";
        VALERIE_WAYLAND_XML = "${pkgs.wayland-scanner}/share/wayland/wayland.xml";
        VALERIE_VPOINTER_XML = "${pkgs.wlr-protocols}/share/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml";
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath gpuiLibs;
        VALERIE_FONT_DIRS = pkgs.lib.concatMapStringsSep ":" (f: "${f}/share/fonts") fonts;
        # viewers (desktop/src/viewers/tools.rs): pdfium loaded at run time, ffmpeg's frames,
        # mpv's sound, typst's compiles; read at run time, else baked in at build time.
        VALERIE_BUILD_PDFIUM = "${pkgs.pdfium}/lib/libpdfium.so";
        VALERIE_BUILD_FFMPEG = pkgs.lib.getExe' pkgs.ffmpeg-headless "ffmpeg";
        VALERIE_BUILD_MPV = pkgs.lib.getExe' pkgs.mpv-unwrapped "mpv";
        VALERIE_BUILD_TYPST = pkgs.lib.getExe' pkgs.typst "typst";
        # browser-host/ (valerie-browser, the CEF host process) builds against this CEF and
        # bakes it in as its RUNPATH
        CEF_PATH = cef;
      };
    };
}
