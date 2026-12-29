# Deployment

This is a tailor-made project that suits our own needs.
There is currently only one live instance, deployed using Nix.

With flakes:

```nix
{
  inputs.catalogue.url = "github:flupe/catalogue?ref=v0.1.0";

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
  `oidc.clientId` (`catalogue` by default), `oidc.groupsClaim` (`groups` by
  default), and `metrics`, described [below](#monitoring). They are in
  `nix/module.nix`.
- This was tested with NixOS 26.11. The Rust of an older one may be too old.
- Without flakes, import `nix/module.nix` directly.
- The secret must not be in the Nix store, which everyone can read.
  Tools like `sops-nix` or `agenix` create such files.
  Only root needs to be able to read it.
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

## Monitoring

The site can give metrics to Prometheus, on another port than its pages. On
NixOS, with Prometheus on the same machine:

```nix
{ config, ... }:
{
  services.catalogue.metrics.enable = true;

  services.prometheus = {
    enable = true;
    listenAddress = "127.0.0.1"; # by default, all of them
    scrapeConfigs = [
      {
        job_name = "catalogue";
        static_configs = [
          {
            targets = [
              "127.0.0.1:${toString config.services.catalogue.metrics.port}"
            ];
          }
        ];
      }
      {
        job_name = "node";
        static_configs = [ { targets = [ "127.0.0.1:9100" ]; } ];
      }
    ];
    # For the backups: it knows the state of the services.
    exporters.node = {
      enable = true;
      listenAddress = "127.0.0.1";
      enabledCollectors = [ "systemd" ];
    };
    ruleFiles = [ ./catalogue-alerts.yaml ];
  };
}
```

- **Anyone who can connect to this port can read the metrics.** By default, only
  the machine itself can. If Prometheus is on another one, set
  `metrics.listenAddress` to an address of a private network, and open
  `metrics.port` (9464 by default) in the firewall only there.
- They contain no names, no searches, and not which objects are visited.
- Without NixOS, use `--metrics-listen 127.0.0.1:9464`. They are at `/metrics`.

| Metric                                   | What it measures              |
|------------------------------------------|-------------------------------|
| `http_request_duration_seconds`          | time to answer a request      |
| `catalogue_update_duration_seconds`      | time to save a change         |
| `catalogue_objects`                      | how many there are, by `kind` |
| `catalogue_trashed_objects`              | how many are in the trash     |
| `catalogue_group_refresh_failures_total` | see below                     |
| `process_resident_memory_bytes`          | memory of the program         |

- The first two are histograms. The first one has labels for the `route`, the
  `method` and the `status`, and also counts the requests.
- Pages wait while a change is saved, and all the saved queries run again. So
  the second one is the first to look at if the site becomes slow: it grows with
  the number of queries.
- `catalogue_group_refresh_failures_total` increases when the site can't ask the
  provider about someone's groups. Meanwhile, they keep those they had.
- The library also gives other `process_` metrics, like the processor time.

Some useful queries:

    # 95% of the pages of each kind take less than this
    histogram_quantile(0.95, sum by (le, route)
      (rate(http_request_duration_seconds_bucket[1h])))

    # Average time of a search
    sum(rate(http_request_duration_seconds_sum{route="/search"}[1h]))
      / sum(rate(http_request_duration_seconds_count{route="/search"}[1h]))

And in `catalogue-alerts.yaml`:

```yaml
groups:
  - name: catalogue
    rules:
      - alert: CatalogueDown
        expr: up{job="catalogue"} == 0
        for: 5m
      - alert: CatalogueErrors
        expr: >
          sum(http_request_duration_seconds_count{status=~"5.."})
          - (sum(http_request_duration_seconds_count{status=~"5.."} offset 15m)
          or vector(0)) > 0
      - alert: CatalogueSlowUpdates
        expr: >
          histogram_quantile(0.95, sum by (le)
          (rate(catalogue_update_duration_seconds_bucket[1h]))) > 0.5
      - alert: CatalogueGroupsNotRefreshed
        expr: increase(catalogue_group_refresh_failures_total[1h]) > 2
      - alert: CatalogueBackupFailed
        expr: >
          node_systemd_unit_state{name="restic-backups-catalogue.service",
          state="failed"} == 1
      - alert: CatalogueBackupTooOld
        expr: >
          time() - node_systemd_timer_last_trigger_seconds{
          name="restic-backups-catalogue.timer"} > 2 * 86400
```

`CatalogueErrors` doesn't use `increase`, which would miss the first error.

The last two are the most important ones: they are about the
[backups](#backups). They only say that the copy was made, not that it can be
restored. To receive these alerts, Prometheus also needs its Alertmanager, which
isn't described here.
