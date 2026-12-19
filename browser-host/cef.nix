# CEF laid out the way the `cef` crate (cef-rs) expects a CEF_PATH: one flat
# directory with libcef.so, its resources and locales, and an archive.json
# naming the version. Symlinks into nixpkgs' cef-binary (built from the same
# Spotify CDN "minimal" archive that cef-rs downloads), so nothing is copied.
# The crate's version (`151.x.y+151.3.16`) must match cef-binary's: the C API
# hash is checked at start-up.
{
  runCommand,
  cef-binary,
}:
runCommand "valerie-cef-${cef-binary.version}" {
  passthru = {inherit (cef-binary) version;};
} ''
  mkdir -p $out
  ln -s ${cef-binary}/Release/* $out/
  ln -s ${cef-binary}/Resources/* $out/
  cat > $out/archive.json <<JSON
  {"type": "minimal", "name": "cef_binary_${cef-binary.version}+nixpkgs", "sha1": ""}
  JSON
''
