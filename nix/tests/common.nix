# What the tests share: the site, behind nginx, and certificates for it and for the
# provider. For NixOS.
{ config, pkgs, ... }:

let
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
  imports = [ ../module.nix ];

  _module.args = { inherit certificate; };

  environment.systemPackages = [ pkgs.sqlite ];

  services.catalogue = {
    enable = true;
    url = "https://catalogue.example.org";
    oidc.clientSecretFile = "/etc/catalogue-secret";
  };
  environment.etc.catalogue-secret = {
    text = "shared-with-the-provider";
    mode = "0400"; # only root
  };

  services.nginx = {
    enable = true;
    recommendedProxySettings = true;
    virtualHosts."catalogue.example.org" = withCertificate // {
      locations."/".proxyPass = "http://127.0.0.1:${toString config.services.catalogue.port}";
    };
    # The tests say where the provider is.
    virtualHosts."auth.example.org" = withCertificate;
  };
  networking.hosts."127.0.0.1" = [
    "catalogue.example.org"
    "auth.example.org"
  ];
  security.pki.certificateFiles = [ "${certificate}/ca.pem" ];
}
