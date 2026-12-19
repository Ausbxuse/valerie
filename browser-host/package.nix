# valerie-browser: the CEF host process (browser-host/), built against nixpkgs'
# cef-binary laid out by ./cef.nix. Its RUNPATH names that CEF directory (build.rs),
# so libcef.so and its resources come from the store wherever it is started.
{
  lib,
  rustPlatform,
  callPackage,
}: let
  cef = callPackage ./cef.nix {};
  fs = lib.fileset;
in
  rustPlatform.buildRustPackage {
    pname = "valerie-browser";
    version = "0.1.0";

    src = fs.toSource {
      root = ../.;
      fileset = fs.unions [
        ./Cargo.toml
        ./Cargo.lock
        ./build.rs
        ./src
        ../browser-wire
      ];
    };
    buildAndTestSubdir = "browser-host";
    cargoRoot = "browser-host";
    # crates.io only: no fixed-output hash to keep in step
    cargoLock.lockFile = ./Cargo.lock;

    cargoBuildFlags = ["--bin" "valerie-browser"];
    doCheck = false;

    env.CEF_PATH = cef;

    # cef-dll-sys copies CEF's runtime next to the build's binaries, and the
    # install hook would ship those copies (465 MB): the binary loads CEF from
    # the store path in its RUNPATH instead.
    postInstall = ''
      rm -rf $out/lib $out/bin/chrome-sandbox
    '';
    postFixup = ''
      patchelf --print-rpath $out/bin/valerie-browser | grep -q ${cef} || { echo "valerie-browser: RUNPATH lost ${cef}"; exit 1; }
    '';

    passthru = {inherit cef;};

    meta = {
      description = "valerie's browser engine: Chromium (CEF) rendering off-screen for valerie's browser column";
      license = lib.licenses.mit; # CEF itself: BSD-3 (cef-binary)
      platforms = ["x86_64-linux" "aarch64-linux"];
      mainProgram = "valerie-browser";
    };
  }
