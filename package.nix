# The installable app: `valerie` (the desktop window, with its .desktop entry and icon) and
# `valerie-server`. Built with crane in two steps so a source change does not recompile the
# dependency crates: valerie-deps (every dependency plus the vendored gpui_linux, from the
# manifests and the lock only) and the workspace crates on top of its target dir.
{
  lib,
  craneLib,
  rustPlatform,
  runCommandLocal,
  patch,
  makeWrapper,
  makeDesktopItem,
  copyDesktopItems,
  pkg-config,
  librsvg,
  patchelf,
  removeReferencesTo,
  # gpui on Linux (linked or dlopen'd at run time)
  wayland,
  libxkbcommon,
  vulkan-loader,
  libGL,
  fontconfig,
  freetype,
  libx11,
  libxcb,
  libxcursor,
  libxi,
  libxrandr,
  # the faces the app loads itself (VALERIE_FONT_DIRS, desktop/src/fonts.rs)
  geist-font,
  maple-mono,
  noto-fonts-color-emoji,
  # the viewers' tools (desktop/src/viewers/tools.rs), baked in as store paths
  pdfium,
  ffmpeg-headless,
  mpv-unwrapped,
  typst,
  # terminals and agents run in tmux; the column reads control-mode replies raw, and tmux < 3.5
  # escapes their 0x1f separators, so the package's own tmux comes first on PATH
  tmux,
  # the browser column (browser-host/package.nix); null builds valerie without it
  valerie-browser ? null,
}: let
  runtimeLibs = [
    wayland libxkbcommon vulkan-loader libGL fontconfig freetype
    libx11 libxcb libxcursor libxi libxrandr
  ];
  fonts = [geist-font maple-mono.NF noto-fonts-color-emoji];
  fs = lib.fileset;
  members = [./desktop ./server ./proto ./browser-wire];

  # The dev shell and packaged builds share the same patched public dependencies.
  cargoVendor = rustPlatform.fetchCargoVendor {
    pname = "valerie";
    version = "0.1.0";
    src = fs.toSource { root = ./.; fileset = ./Cargo.lock; };
    hash = "sha256-oF4L0mpO9LjERLixOGfyg7Ny8aaUQmWjRwB+yg14K6k=";
  };
  cargoVendorDir = runCommandLocal "valerie-cargo-vendor" {nativeBuildInputs = [patch];} ''
    mkdir -p $out/zed
    zed=$(dirname ${cargoVendor}/source-git-*/gpui-0.2.2)
    cp -r "$zed"/. $out/zed/
    chmod -R u+w $out/zed
    mkdir -p crates
    mv $out/zed/gpui-0.2.2 crates/gpui
    mv $out/zed/gpui_wgpu-0.1.0 crates/gpui_wgpu
    patch -p1 < ${./nix/gpui.patch}
    mv crates/gpui $out/zed/gpui-0.2.2
    mv crates/gpui_wgpu $out/zed/gpui_wgpu-0.1.0
    substitute ${cargoVendor}/.cargo/config.toml $out/config.toml \
      --replace-fail "@vendor@/$(basename "$zed")" "$out/zed" --subst-var-by vendor ${cargoVendor}
  '';

  # crane strips cargoVendorDir's path, not the crate sources it points at (panic locations):
  # without this the closure keeps all ~900 MiB of them.
  stripVendor = ''
    find $out/bin -type f -exec remove-references-to -t ${cargoVendor} {} +
  '';

  common = {
    pname = "valerie";
    version = "0.1.0";
    inherit cargoVendorDir;
    strictDeps = true;
    nativeBuildInputs = [pkg-config makeWrapper patchelf removeReferencesTo];
    buildInputs = runtimeLibs;
    cargoExtraArgs = "--locked -p valerie -p valerie-server";
    # The tests need tmux and a GPU window; they run in the dev shell (scripts/check).
    doCheck = false;
  };

  # 1. The dependencies; vendor/ (path dependencies) is put back as real source.
  cargoArtifacts = craneLib.buildDepsOnly (common
    // {
      src = fs.toSource {
        root = ./.;
        fileset = fs.unions [./Cargo.toml ./Cargo.lock (fs.unions (map (fs.fileFilter (f: f.name == "Cargo.toml")) members)) ./vendor];
      };
      extraDummyScript = ''
        rm -rf $out/vendor
        cp -r ${./vendor} $out/vendor
        chmod -R u+w $out/vendor
      '';
      cargoCheckCommand = "true";
    });

  src = fs.toSource {
    root = ./.;
    fileset = fs.unions [./Cargo.toml ./Cargo.lock ./desktop ./server ./proto ./browser-wire ./vendor ./dist];
  };

  desktopItem = makeDesktopItem {
    name = "valerie";
    desktopName = "Valerie";
    genericName = "Agents";
    comment = "Chat with your coding agents";
    exec = "valerie";
    icon = "valerie";
    categories = ["Development" "Utility"];
    # gpui does not consume the launcher's activation token
    startupNotify = false;
    # the Wayland app_id the window sets (GNOME's dock grouping and window rules match it)
    startupWMClass = "valerie";
  };

  server = craneLib.buildPackage (common
    // {
      pname = "valerie-server";
      inherit cargoArtifacts src;
      cargoExtraArgs = "--locked -p valerie-server";
      postFixup = stripVendor + ''
        wrapProgram $out/bin/valerie-server --prefix PATH : ${lib.makeBinPath [tmux]}
      '';
      meta = {
        description = "valerie's server: agents, terminals and files over HTTP";
        platforms = lib.platforms.linux;
        mainProgram = "valerie-server";
      };
    });
  # 2. Our crates on top.
  makeDesktop = standalone: craneLib.buildPackage (common
    // {
      inherit cargoArtifacts src;
      pname = if standalone then "valerie-local" else "valerie";
      # Match buildDepsOnly's package set. Changing Cargo's feature unification
      # here would rebuild GPUI and its dependencies after every source edit.
      nativeBuildInputs = common.nativeBuildInputs ++ [librsvg copyDesktopItems];
      desktopItems = [desktopItem];

      # option_env! in desktop/src/viewers/tools.rs: the viewers find their tools without PATH.
      env = {
        VALERIE_BUILD_PDFIUM = "${pdfium}/lib/libpdfium.so";
        VALERIE_BUILD_FFMPEG = lib.getExe' ffmpeg-headless "ffmpeg";
        VALERIE_BUILD_MPV = lib.getExe' mpv-unwrapped "mpv";
        VALERIE_BUILD_TYPST = lib.getExe' typst "typst";
      } // lib.optionalAttrs standalone {
        VALERIE_BUILD_LOCAL_SERVER = "${builtins.placeholder "out"}/libexec/valerie-server";
      } // lib.optionalAttrs (valerie-browser != null) {
        # desktop/src/browser/launch.rs: the CEF host process, started when a browser column opens
        VALERIE_BUILD_BROWSER = lib.getExe valerie-browser;
      };

      postInstall = ''
        install -Dm644 dist/valerie.svg $out/share/icons/hicolor/scalable/apps/valerie.svg
        for s in 48 128 256; do
          mkdir -p $out/share/icons/hicolor/''${s}x''${s}/apps
          rsvg-convert -w $s -h $s dist/valerie.svg -o $out/share/icons/hicolor/''${s}x''${s}/apps/valerie.png
        done
      '';

      # Ubuntu's Vulkan manifests name the host driver by soname. Prefer the Nix
      # runtime, then let the dynamic loader resolve the driver and its dependencies.
      # The desktop restores the caller's environment before starting any children.
      postFixup = stripVendor + (if standalone then ''
        mkdir -p $out/libexec
        mv $out/bin/valerie-server $out/libexec/
      '' else ''
        rm $out/bin/valerie-server
      '') + ''
        patchelf ${lib.optionalString standalone "--force-rpath"} --add-rpath ${lib.makeLibraryPath runtimeLibs} $out/bin/valerie
        wrapProgram $out/bin/valerie \
          ${lib.optionalString standalone ''
            --run 'if [[ -d /usr/lib/x86_64-linux-gnu ]]; then
              export VALERIE_RESTORE_LD_PATH="''${LD_LIBRARY_PATH-}"
              export LD_LIBRARY_PATH="''${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}/usr/lib/x86_64-linux-gnu"
            fi' \
          ''}--set-default VALERIE_FONT_DIRS ${lib.concatMapStringsSep ":" (f: "${f}/share/fonts") fonts} \
          --prefix PATH : ${lib.makeBinPath [tmux]}
      '';

      meta = {
        description = "valerie: chat with your coding agents (gpui)";
        platforms = lib.platforms.linux;
        mainProgram = "valerie";
      };
    });
in {
  inherit server cargoVendorDir;
  desktop = makeDesktop false;
  local = makeDesktop true;
}
