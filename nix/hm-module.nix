# home-manager module: programs.valerie.enable installs the desktop app (its desktop entry and
# icon come with the package, so the app grid and the dock find it); server.enable runs
# valerie-server as a systemd user service on the machine beside the agents. Any distro
# (standalone home-manager) and NixOS. `self` is valerie's flake (flake.nix homeModules).
self: {config, lib, pkgs, ...}: let
  cfg = config.programs.valerie;
  system = pkgs.stdenv.hostPlatform.system;
  toml = pkgs.formats.toml {};
  server = import ./server-args.nix lib;
in {
  options.programs.valerie = {
    enable = lib.mkEnableOption "valerie, the workspace for your coding agents";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${system}.valerie;
      defaultText = lib.literalExpression "valerie.packages.\${system}.valerie";
      description = "The desktop app (bundles its fonts, tmux and the browser column's host).";
    };
    settings = lib.mkOption {
      type = toml.type;
      default = {};
      example = {theme = "dark";};
      description = "Written to ~/.config/valerie/config.toml. The settings sheet writes the same file, so use this only for a fully declarative setup.";
    };
    server = server.options // {
      package = lib.mkOption {
        type = lib.types.package;
        default = self.packages.${system}.valerie-server;
        defaultText = lib.literalExpression "valerie.packages.\${system}.valerie-server";
      };
    };
  };

  config = lib.mkMerge [
    (lib.mkIf cfg.enable {
      home.packages = [cfg.package];
      xdg.configFile."valerie/config.toml" = lib.mkIf (cfg.settings != {}) {
        source = toml.generate "valerie-config.toml" cfg.settings;
      };
    })
    (lib.mkIf cfg.server.enable {
      systemd.user.services.valerie-server = {
        Unit.Description = "valerie-server: the agents, terminals and notes for valerie's apps";
        Service = {
          ExecStart = server.command cfg.server;
          Restart = "on-failure";
          RestartSec = 3;
          Environment = ["TMUX_TMPDIR=%t"];
        };
        Install.WantedBy = ["default.target"];
      };
    })
  ];
}
