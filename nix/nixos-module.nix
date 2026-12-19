# NixOS module: programs.valerie.enable installs the desktop app system-wide (with the GPU
# drivers gpui draws with); server.enable runs valerie-server as a systemd user service for
# every user. `self` is valerie's flake (flake.nix nixosModules).
self: {config, lib, pkgs, ...}: let
  cfg = config.programs.valerie;
  system = pkgs.stdenv.hostPlatform.system;
  server = import ./server-args.nix lib;
in {
  options.programs.valerie = {
    enable = lib.mkEnableOption "valerie, the workspace for your coding agents";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${system}.valerie;
      defaultText = lib.literalExpression "valerie.packages.\${system}.valerie";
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
      environment.systemPackages = [cfg.package];
      # gpui draws with Vulkan: the drivers under /run/opengl-driver
      hardware.graphics.enable = lib.mkDefault true;
    })
    (lib.mkIf cfg.server.enable {
      systemd.user.services.valerie-server = {
        description = "valerie-server: the agents, terminals and notes for valerie's apps";
        wantedBy = ["default.target"];
        environment.TMUX_TMPDIR = "%t";
        serviceConfig = {
          ExecStart = server.command cfg.server;
          Restart = "on-failure";
          RestartSec = 3;
        };
      };
    })
  ];
}
