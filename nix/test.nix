# Installs the service with nginx and Kanidm, then logs in.
{ pkgs, ... }:

let
  adminPassword = "very-long-password-of-the-admin";
  # Kanidm refuses those that are easy to guess.
  password = "vq7-Tundra-Kxw94-mollusc-Zed";

  # An authority, and a certificate for all the sites.
  certificate = pkgs.runCommand "certificate" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out
    new() { openssl req -x509 -newkey rsa:2048 -nodes -days 36500 "$@"; }
    new -subj "/CN=Test authority" -keyout ca-key.pem -out $out/ca.pem
    new -subj /CN=example.org -CA $out/ca.pem -CAkey ca-key.pem \
      -addext basicConstraints=critical,CA:FALSE \
      -addext subjectAltName=DNS:catalogue.example.org,DNS:auth.example.org \
      -keyout $out/key.pem -out $out/cert.pem
  '';

  withCertificate = {
    forceSSL = true;
    sslCertificate = "${certificate}/cert.pem";
    sslCertificateKey = "${certificate}/key.pem";
  };
in
{
  name = "catalogue-kanidm";

  nodes.machine =
    { config, ... }:
    {
      imports = [ ./module.nix ];

      environment.systemPackages = [ pkgs.sqlite ];

      services.catalogue = {
        enable = true;
        url = "https://catalogue.example.org";
        metrics.enable = true;
        oidc = {
          issuer = "https://auth.example.org/oauth2/openid/catalogue";
          groupsClaim = "catalogue_groups";
          clientSecretFile = "/etc/catalogue-secret";
        };
      };
      environment.etc = {
        catalogue-secret = {
          text = "shared-with-the-provider";
          mode = "0440"; # only root, and Kanidm
          group = "kanidm";
        };
        "kanidm-tls/cert.pem".source = "${certificate}/cert.pem";
        "kanidm-tls/key.pem" = {
          source = "${certificate}/key.pem";
          user = "kanidm";
          mode = "0400";
        };
      };

      services.nginx = {
        enable = true;
        recommendedProxySettings = true;
        virtualHosts."catalogue.example.org" = withCertificate // {
          locations."/".proxyPass = "http://127.0.0.1:${toString config.services.catalogue.port}";
        };
        virtualHosts."auth.example.org" = withCertificate // {
          locations."/".proxyPass = "https://127.0.0.1:8443";
        };
      };
      networking.hosts."127.0.0.1" = [
        "catalogue.example.org"
        "auth.example.org"
      ];
      security.pki.certificateFiles = [ "${certificate}/ca.pem" ];

      services.kanidm = {
        package = pkgs.kanidmWithSecretProvisioning_1_12;
        client.enable = true;
        client.settings.uri = "https://auth.example.org";
        server = {
          enable = true;
          settings = {
            domain = "auth.example.org";
            origin = "https://auth.example.org";
            bindaddress = "127.0.0.1:8443";
            tls_chain = "/etc/kanidm-tls/cert.pem";
            tls_key = "/etc/kanidm-tls/key.pem";
          };
        };
        provision = {
          enable = true;
          acceptInvalidCerts = true; # it connects to "localhost"
          idmAdminPasswordFile = pkgs.writeText "password" adminPassword;

          groups = {
            catalogue_users = { };
            cinema = { };
            music = { };
          };
          persons.lucas = {
            displayName = "Lucas";
            groups = [
              "catalogue_users"
              "cinema"
            ];
          };
          systems.oauth2.catalogue = {
            displayName = "Catalogue";
            originUrl = "https://catalogue.example.org/auth/callback";
            originLanding = "https://catalogue.example.org";
            basicSecretFile = "/etc/catalogue-secret";
            preferShortUsername = true;
            scopeMaps.catalogue_users = [
              "openid"
              "profile"
            ];
            claimMaps.catalogue_groups.valuesByGroup = {
              cinema = [ "cinema" ];
              music = [ "music" ];
            };
          };
        };
      };
    };

  testScript = ''
    import json

    machine.wait_for_unit("catalogue.service")
    machine.wait_for_unit("nginx.service")
    machine.wait_for_unit("kanidm.service")

    curl = "curl --silent --show-error --fail-with-body --cookie jar --cookie-jar jar "
    site = "https://catalogue.example.org"
    auth = "https://auth.example.org"
    db = "sqlite3 /var/lib/catalogue/catalogue.db "
    login_admin = "KANIDM_PASSWORD='${adminPassword}' kanidm login -D idm_admin"
    kanidm = "kanidm {} -D idm_admin"


    def call(path, body=None, headers=()):
        """Calls Kanidm, and returns its answer."""
        options = "".join(f" --header '{header}'" for header in headers)
        if body is not None:
            options += f" --json '{json.dumps(body)}'"
        return json.loads(machine.succeed(f"{curl} {options} '{auth}{path}'") or "null")


    def token_of(user, password):
        """Logs in to Kanidm, as its own pages do."""
        user = {"username": user, "issue": "token", "privileged": True}
        call("/v1/auth", {"step": {"init2": user}})
        call("/v1/auth", {"step": {"begin": "password"}})
        done = call("/v1/auth", {"step": {"cred": {"password": password}}})
        return [f"Authorization: Bearer {done['state']['success']}"]


    def groups():
        """The groups of Lucas in the site, after it has asked Kanidm again."""
        machine.succeed(db + "'UPDATE login SET checked = 0'")
        assert "Log out" in machine.succeed(f"{curl} {site}/")
        return machine.succeed(db + "'SELECT person FROM membership ORDER BY person'").split()


    with subtest("choose a password"):
        machine.succeed(login_admin)
        machine.succeed(
            kanidm.format("group account-policy credential-type-minimum idm_all_persons any")
        )
        admin = token_of("idm_admin", "${adminPassword}")
        update, _ = call("/v1/person/lucas/_credential/_update", headers=admin)
        call("/v1/credential/_update", [{"password": "${password}"}, update])
        call("/v1/credential/_commit", update)

    with subtest("log in with Kanidm"):
        login = machine.succeed(
            f"{curl} --output /dev/null --write-out '%{{redirect_url}}' {site}/login?to=/trash"
        )
        assert login.startswith(auth), login
        lucas = token_of("lucas", "${password}")
        # The page that asks if we agree uses these two addresses.
        asked = call(login.removeprefix(auth).replace("/ui/oauth2", "/oauth2/authorise"), headers=lucas)
        consent = asked["ConsentRequested"]["consent_token"]
        back = machine.succeed(
            f"{curl} --header '{lucas[0]}' --output /dev/null --write-out '%{{redirect_url}}'"
            f" '{auth}/oauth2/authorise/permit?token={consent}'"
        )
        page = machine.succeed(f"{curl} --location '{back}'")
        assert "Trash" in page and "Log out" in page, page
        # Neither has a domain, and the groups of Kanidm itself aren't there.
        owners = machine.succeed(db + "'SELECT owner FROM object ORDER BY owner'").split()
        assert owners == ["@cinema", "public", "users", "~lucas"], owners

    with subtest("change the groups, without logging in again"):
        assert groups() == ["@cinema"]
        machine.succeed(kanidm.format("group add-members music lucas"))
        assert groups() == ["@cinema", "@music"]
        machine.succeed(kanidm.format("group remove-members cinema lucas"))
        assert groups() == ["@music"]

    with subtest("change how long the tokens work"):
        machine.succeed(
            kanidm.format("system oauth2 set-refresh-token-expiry catalogue 604800")
        )
        assert groups() == ["@music"]
        machine.systemctl("restart kanidm")
        machine.wait_for_unit("kanidm.service")
        machine.succeed(login_admin)
        assert "604800" in machine.succeed(kanidm.format("system oauth2 get catalogue"))
        # And its members are again those of the configuration.
        assert groups() == ["@cinema"]

    with subtest("read the metrics"):
        metrics = machine.succeed("curl --fail http://127.0.0.1:9464/metrics").splitlines()
        tags = machine.succeed(db + "\"SELECT count(*) FROM object WHERE kind = 'tag'\"").strip()
        assert f'catalogue_objects{{kind="tag"}} {tags}' in metrics, (tags, metrics)
        for start in ["process_resident_memory_bytes ", 'http_request_duration_seconds_bucket{route="/"']:
            assert any(line.startswith(start) for line in metrics), (start, metrics)
        assert not any("lucas" in line for line in metrics), metrics
        # They aren't on the site.
        machine.fail(f"{curl} {site}/metrics")

    with subtest("log out of Kanidm"):
        call("/v1/logout", headers=lucas)
        machine.succeed(db + "'UPDATE login SET checked = 0'")
        assert "Log in" in machine.succeed(f"{curl} {site}/")
  '';
}
