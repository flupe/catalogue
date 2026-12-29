# The service `catalogue`, for NixOS. The database is in /var/lib/catalogue.
{
  config,
  lib,
  pkgs,
  utils,
  ...
}:

let
  cfg = config.services.catalogue;
  inherit (lib) mkOption types;
  # IPv6 addresses need brackets.
  withPort =
    address: port:
    if lib.hasInfix ":" address then "[${address}]:${toString port}" else "${address}:${toString port}";
in
{
  options.services.catalogue = {
    enable = lib.mkEnableOption "Catalogue, a collaborative bookmark index";

    package = mkOption {
      type = types.package;
      default = pkgs.callPackage ./package.nix { };
      defaultText = lib.literalMD "the one of this repository";
      description = "The package to use.";
    };

    url = mkOption {
      type = types.str;
      example = "https://catalogue.example.org";
      description = ''
        Public address of the site. The OpenID Connect provider must accept to send
        people back to `''${url}/auth/callback`.
      '';
    };

    listenAddress = mkOption {
      type = types.str;
      default = "127.0.0.1";
      description = ''
        IP address to listen on. The site only speaks HTTP, so it should stay behind
        a reverse proxy.
      '';
    };

    port = mkOption {
      type = types.port;
      default = 8080;
      description = "Port to listen on.";
    };

    metrics = {
      enable = lib.mkEnableOption "metrics for Prometheus, at `/metrics` on another port than the site";

      listenAddress = mkOption {
        type = types.str;
        default = "127.0.0.1";
        description = ''
          IP address to listen on. Whoever can connect to it can read the metrics,
          without a login.
        '';
      };

      port = mkOption {
        type = types.port;
        default = 9464;
        description = "Port to listen on.";
      };
    };

    oidc = {
      issuer = mkOption {
        type = types.str;
        example = "https://auth.example.org";
        description = "Address of the OpenID Connect provider, exactly as it calls itself.";
      };

      clientId = mkOption {
        type = types.str;
        default = "catalogue";
        description = "Name of this site for the provider.";
      };

      groupsClaim = mkOption {
        type = types.str;
        default = "groups";
        example = "catalogue_groups";
        description = ''
          The claim where the provider puts the groups of each person. With another one
          than `groups`, the scope `groups` isn't requested.
        '';
      };

      clientSecretFile = mkOption {
        # Not `types.path`, which would accept a file that ends up in the store.
        type = types.pathWith {
          inStore = false;
          absolute = true;
        };
        example = "/run/secrets/catalogue-client-secret";
        description = ''
          File containing the secret shared with the provider. It is read by systemd,
          so it can belong to root.
        '';
      };
    };
  };

  config = lib.mkIf cfg.enable {
    systemd.services.catalogue = {
      description = "Catalogue, a collaborative bookmark index";
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" ];

      serviceConfig = {
        # %S is /var/lib, and %d is where systemd puts the credentials.
        ExecStart =
          utils.escapeSystemdExecArgs [
            (lib.getExe cfg.package)
            "--listen"
            (withPort cfg.listenAddress cfg.port)
            "--url"
            cfg.url
            "--issuer"
            cfg.oidc.issuer
            "--client-id"
            cfg.oidc.clientId
            "--groups-claim"
            cfg.oidc.groupsClaim
          ]
          + lib.optionalString cfg.metrics.enable " --metrics-listen ${withPort cfg.metrics.listenAddress cfg.metrics.port}"
          + " --db %S/catalogue/catalogue.db --client-secret-file %d/client-secret";
        LoadCredential = "client-secret:${cfg.oidc.clientSecretFile}";
        StateDirectory = "catalogue";
        StateDirectoryMode = "0700";
        DynamicUser = true;
        Restart = "on-failure";
        UMask = "0077";

        # It only needs its database and the network.
        CapabilityBoundingSet = "";
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        PrivateDevices = true;
        PrivateUsers = true;
        ProcSubset = "pid";
        ProtectClock = true;
        ProtectControlGroups = true;
        ProtectHome = true;
        ProtectHostname = true;
        ProtectKernelLogs = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ProtectProc = "invisible";
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX" # to look up host names
        ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        SystemCallArchitectures = "native";
        SystemCallFilter = [
          "@system-service"
          "~@privileged"
        ];
      };
    };
  };
}
