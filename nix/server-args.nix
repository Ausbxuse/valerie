# valerie-server's options and its command line, shared by the home-manager and NixOS modules
# (server/src/main.rs reads the arguments).
lib: {
  options = {
    enable = lib.mkEnableOption "valerie-server, on the machine the agents run on";
    address = lib.mkOption {
      type = lib.types.str;
      default = "127.0.0.1:7900";
      example = "192.0.2.4:7900";
      description = "Where it listens (a tailnet address to serve other machines).";
    };
    clients = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [];
      example = ["192.0.2.1" "192.0.2.10"];
      description = "The only peers allowed (required for a non-loopback listener unless configured in hosts.json).";
    };
    vault = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/home/me/Notes";
      description = "The notes folder whose Home.md holds the todos (null: ~/Valkrie).";
    };
    workers = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = {};
      example = {gpu-001 = "http://127.0.0.1:7908";};
      description = "Other machines' servers whose agents this one serves too.";
    };
  };

  command = s:
    lib.escapeShellArgs ([(lib.getExe s.package) s.address]
      ++ lib.optionals (s.clients != []) ["--clients" (lib.concatStringsSep "," s.clients)]
      ++ lib.optionals (s.vault != null) ["--vault" s.vault]
      ++ lib.concatLists (lib.mapAttrsToList (n: u: ["--worker" "${n}=${u}"]) s.workers));
}
