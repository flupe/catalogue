# Installs the service with nginx and Authelia, then logs in.
{ pkgs, ... }:

let
  # An authority, and a certificate for both sites.
  certificate = pkgs.runCommand "certificate" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out
    new() { openssl req -x509 -newkey rsa:2048 -nodes -days 36500 "$@"; }
    new -subj "/CN=Test authority" -keyout ca-key.pem -out $out/ca.pem
    new -subj /CN=example.org -CA $out/ca.pem -CAkey ca-key.pem \
      -addext basicConstraints=critical,CA:FALSE \
      -addext subjectAltName=DNS:catalogue.example.org,DNS:auth.example.org \
      -keyout $out/key.pem -out $out/cert.pem
  '';

  # Its module refuses those in the store.
  forAuthelia =
    file:
    file
    // {
      user = "authelia-main";
      mode = "0400";
    };
  secret = forAuthelia { text = "not-a-secret-because-this-is-only-a-test"; };

  proxy = port: {
    forceSSL = true;
    sslCertificate = "${certificate}/cert.pem";
    sslCertificateKey = "${certificate}/key.pem";
    locations."/".proxyPass = "http://127.0.0.1:${toString port}";
  };
in
{
  name = "catalogue-login";

  nodes.machine =
    { config, ... }:
    {
      imports = [ ./module.nix ];

      environment.systemPackages = [ pkgs.sqlite ];

      services.catalogue = {
        enable = true;
        url = "https://catalogue.example.org";
        oidc.issuer = "https://auth.example.org";
        oidc.clientSecretFile = "/etc/catalogue-secret";
      };
      environment.etc.catalogue-secret = {
        text = "shared-with-authelia";
        mode = "0400"; # only root
      };

      services.nginx = {
        enable = true;
        recommendedProxySettings = true;
        virtualHosts."catalogue.example.org" = proxy config.services.catalogue.port;
        virtualHosts."auth.example.org" = proxy 9091;
      };
      networking.hosts."127.0.0.1" = [
        "catalogue.example.org"
        "auth.example.org"
      ];
      security.pki.certificateFiles = [ "${certificate}/ca.pem" ];

      services.authelia.instances.main = {
        enable = true;
        secrets = {
          jwtSecretFile = "/etc/authelia/jwt";
          storageEncryptionKeyFile = "/etc/authelia/storage";
          sessionSecretFile = "/etc/authelia/session";
          oidcHmacSecretFile = "/etc/authelia/hmac";
          oidcIssuerPrivateKeyFile = "/etc/authelia/key.pem";
        };
        settings = {
          access_control.default_policy = "one_factor";
          authentication_backend.file.path = "/etc/authelia-users.yml";
          notifier.filesystem.filename = "/var/lib/authelia-main/notifications";
          session.cookies = [
            {
              domain = "example.org";
              authelia_url = "https://auth.example.org";
            }
          ];
          storage.local.path = "/var/lib/authelia-main/db.sqlite3";
          identity_providers.oidc.clients = [
            {
              client_id = "catalogue";
              # of "shared-with-authelia"
              client_secret = "$pbkdf2-sha512$310000$8kgnvpcuKVWrEJ7cepjF/w$VoAm0.Ocu/1cZXSohrQLPM83FpXHlioV.nzAVEpf0KveqE22j6fM7iCzZHqvQ769FSb3dh7MdyQQJugpH41p5Q";
              redirect_uris = [ "https://catalogue.example.org/auth/callback" ];
              scopes = [
                "openid"
                "profile"
                "groups"
                "offline_access"
              ];
              grant_types = [
                "authorization_code"
                "refresh_token"
              ];
              authorization_policy = "one_factor";
            }
          ];
        };
      };
      environment.etc."authelia/jwt" = secret;
      environment.etc."authelia/storage" = secret;
      environment.etc."authelia/session" = secret;
      environment.etc."authelia/hmac" = secret;
      environment.etc."authelia/key.pem" = forAuthelia { source = "${certificate}/key.pem"; };
      # The password is "authelia".
      environment.etc."authelia-users.yml".text = ''
        users:
          lucas:
            displayname: Lucas
            email: lucas@example.org
            password: "$argon2id$v=19$m=8192,t=3,p=4$x9PfueGWODbB3q287FgZQQ$oTsEp6k2pb1SAH2y3YyhLdEMBkCIXwhZkZJW6int8iU"
            groups: [cinema]
      '';
    };

  testScript = ''
    import json

    machine.wait_for_unit("catalogue.service")
    machine.wait_for_unit("nginx.service")
    machine.wait_for_open_port(8080)
    machine.wait_for_open_port(9091)

    curl = "curl --silent --show-error --cookie jar --cookie-jar jar "
    site = "https://catalogue.example.org"

    with subtest("visitors can read"):
        assert "Log in" in machine.succeed(f"{curl} --fail {site}/")

    with subtest("log in with Authelia"):
        login = machine.succeed(
            f"{curl} --output /dev/null --write-out '%{{redirect_url}}' {site}/login?to=/trash"
        )
        assert login.startswith("https://auth.example.org/"), login
        machine.succeed(
            f"{curl} --fail --json '"
            '{"username": "lucas", "password": "authelia", "keepMeLoggedIn": false}'
            "' https://auth.example.org/api/firstfactor"
        )
        # It asks if we agree, because of the scope offline_access.
        consent = machine.succeed(
            f"{curl} --fail --location --output /dev/null --write-out '%{{url_effective}}' '{login}'"
        )
        flow = consent.split("flow_id=")[1]
        answer = {
            "flow_id": flow,
            "client_id": "catalogue",
            "consent": True,
            "pre_configure": False,
            "claims": [],
        }
        accepted = machine.succeed(
            f"{curl} --fail --json '{json.dumps(answer)}' https://auth.example.org/api/oidc/consent"
        )
        # Authelia now sends us back to the page that we wanted.
        back = json.loads(accepted)["data"]["redirect_uri"]
        page = machine.succeed(f"{curl} --fail --location '{back}'")
        assert "Trash" in page and "@cinema" in page, page

    with subtest("ask Authelia about the groups again"):
        db = "sqlite3 /var/lib/catalogue/catalogue.db "
        machine.succeed(db + "'UPDATE login SET checked = 0'")
        assert "Log out" in machine.succeed(f"{curl} --fail {site}/")
        checked = machine.succeed(db + "'SELECT unixepoch() - checked < 60 FROM login'")
        assert checked.strip() == "1", checked
        machine.fail("journalctl --unit catalogue | grep -E 'update the groups|log in again'")

    with subtest("the database is private, and survives a restart"):
        machine.succeed("test -f /var/lib/catalogue/catalogue.db")
        machine.succeed("test $(stat -L -c %a /var/lib/catalogue) = 700")
        machine.succeed(
            f"{curl} --fail --location -H 'Origin: {site}' {site}/add/tag"
            " -d title=Movies -d key=movies -d owner=public -d see=public -d tags="
        )
        machine.systemctl("restart catalogue")
        machine.wait_for_open_port(8080)
        assert "public/movies" in machine.succeed(
            f"{curl} --fail '{site}/search?q=kind:tag' | sed 's/<[^>]*>//g'"
        )
  '';
}
