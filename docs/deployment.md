# Deployment

On NixOS, with flakes:

```nix
{
  inputs.catalogue.url = "github:flupe/catalogue";

  outputs = { nixpkgs, catalogue, ... }: {
    nixosConfigurations.my-server = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [ ./configuration.nix catalogue.nixosModules.default ];
    };
  };
}
```

Then in `configuration.nix`:

```nix
{ config, ... }:
{
  services.catalogue = {
    enable = true;
    url = "https://catalogue.example.org";
    oidc = {
      issuer = "https://auth.example.org";
      clientSecretFile = "/run/secrets/catalogue";
    };
  };

  services.nginx = {
    enable = true;
    recommendedProxySettings = true;
    virtualHosts."catalogue.example.org" = {
      enableACME = true;
      forceSSL = true;
      locations."/".proxyPass =
        "http://127.0.0.1:${toString config.services.catalogue.port}";
    };
  };
}
```

- The other options are `package`, `listenAddress`, `port` (8080 by default),
  `oidc.clientId` (`catalogue` by default) and `oidc.groupsClaim` (`groups` by
  default). They are in `nix/module.nix`.
- This was tested with NixOS 26.11. The Rust of an older one may be too old.
- Without flakes, import `nix/module.nix` directly.
- The secret must not be in the Nix store, which everyone can read. Tools like
  `sops-nix` or `agenix` create such files. Only root needs to be able to read
  it.
- The database is `/var/lib/catalogue/catalogue.db`.
- Tables are updated when a new version starts, and there is no way back: make a
  copy first, as described below.

The provider must know the site too: see below for [Kanidm](#kanidm),
and [Login](../README.md#login) for what others need.
`nix flake check` tries Kanidm in a virtual machine: it installs the site with
nginx and the provider, logs in, and changes groups.

## Kanidm

As `idm_admin`, or someone else who can manage applications:

    kanidm group create catalogue_users
    kanidm group add-members catalogue_users lucas

    kanidm system oauth2 create catalogue Catalogue \
      https://catalogue.example.org
    kanidm system oauth2 add-redirect-url catalogue \
      https://catalogue.example.org/auth/callback
    kanidm system oauth2 prefer-short-username catalogue
    kanidm system oauth2 update-scope-map catalogue catalogue_users \
      openid profile

    # For each group that the site should know:
    kanidm system oauth2 update-claim-map catalogue catalogue_groups \
      cinema cinema

    # The secret, for `clientSecretFile`:
    kanidm system oauth2 show-basic-secret catalogue

And for the site:

```nix
services.catalogue.oidc = {
  issuer = "https://auth.example.org/oauth2/openid/catalogue";
  groupsClaim = "catalogue_groups";
  clientSecretFile = "/run/secrets/catalogue";
};
```

- The issuer ends with the name of the application, which is also `oidc.clientId`.
- Only the members of `catalogue_users` can log in.
- **Use `prefer-short-username` before the first login.** Without it, names have
  a domain, like `~lucas@auth.example.org`.
  Changing it later makes everyone somebody new, who doesn't own what they had.
- `update-claim-map` takes the name of a group in Kanidm, then its name on the
  site. The site doesn't see the other groups. Without `groupsClaim`, it would
  ask for the scope `groups`, where Kanidm puts all of them, each one twice: as
  an identifier, and as a name with a domain.
- There is no need for `offline_access`: Kanidm always gives a refresh token. It
  works for 16 hours, and is replaced each time the site uses it. So someone who
  doesn't come back for 16 hours must log in again.

  To extend this limit to 7 days, like our sessions:

      kanidm system oauth2 set-refresh-token-expiry catalogue 604800

- Someone who logs out of Kanidm is also logged out of the site, at most 15 minutes later.

On NixOS, the server of Kanidm can do most of this by itself:

```nix
{ pkgs, ... }:
{
  services.kanidm = {
    # To choose the secret of the site, rather than let Kanidm do it.
    package = pkgs.kanidmWithSecretProvisioning_1_12;

    provision = {
      enable = true;
      groups.catalogue_users.members = [ "lucas" ];
      groups.cinema.members = [ "lucas" ];

      systems.oauth2.catalogue = {
        displayName = "Catalogue";
        originUrl = "https://catalogue.example.org/auth/callback";
        originLanding = "https://catalogue.example.org";
        basicSecretFile = "/run/secrets/catalogue";
        preferShortUsername = true;
        scopeMaps.catalogue_users = [ "openid" "profile" ];
        claimMaps.catalogue_groups.valuesByGroup = {
          cinema = [ "cinema" ];
        };
      };
    };
  };
}
```

- The user `kanidm` must be able to read `basicSecretFile`.
  If the site is on the same machine, both can use the same file.
- The members of these groups are set again each time Kanidm starts.
  To manage them with the command `kanidm` instead, add `overwriteMembers = false` to each group.
- There is no option for `set-refresh-token-expiry`: use the command, once.

## Backups

Everything is in the database. While the site is running, don't copy this file directly,
because the last changes may be in the one beside it. Ask SQLite, as root:

    sqlite3 /var/lib/catalogue/catalogue.db ".backup copy.db"

On NixOS, `restic` can do it every day, and send the copy to another machine:

```nix
{ pkgs, ... }:
{
  services.restic.backups.catalogue = {
    backupPrepareCommand = ''
      ${pkgs.coreutils}/bin/install -d -m 700 /var/backup/catalogue
      ${pkgs.sqlite}/bin/sqlite3 /var/lib/catalogue/catalogue.db \
        ".backup /var/backup/catalogue/catalogue.db"
    '';
    paths = [ "/var/backup/catalogue" ];

    repository = "sftp:backup@other-machine.example.org:catalogue";
    # It encrypts the copies: keep it elsewhere too.
    passwordFile = "/run/secrets/restic";
    initialize = true; # creates the repository the first time

    timerConfig = {
      OnCalendar = "daily";
      Persistent = true; # catches up if the machine was off
    };
    pruneOpts = [
      "--keep-daily 7"
      "--keep-weekly 5"
      "--keep-monthly 12"
    ];
  };
}
```

- With `sftp`, root needs an SSH key that the other machine accepts.
  `restic` has many other kinds of repositories.
- `systemctl start restic-backups-catalogue` makes a copy now,
  and `restic-catalogue snapshots` lists them.
- To go back to the last one, as root:

      restic-catalogue restore latest --target /tmp/restored
      systemctl stop catalogue
      cd /var/lib/catalogue
      rm -f catalogue.db-wal catalogue.db-shm
      cp /tmp/restored/var/backup/catalogue/catalogue.db catalogue.db
      systemctl start catalogue

Try this once before you need it.
