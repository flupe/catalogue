## Development

Implemented in Rust. Page rendering is server-side.
Minimal javascript for autocompletion and other (small) UI conveniences.
Everything is saved with SQLite. This may change later.
Queries are run in memory, as explained in [How queries are run](docs/engine.md).

To try the site with a made-up catalogue, without a login,
seen by everyone or by `user` (who can also change it, until the server stops):

    cargo run
    cargo run -- --viewer user

The other options are described by `cargo run -- --help`.

### Livereloading

To see each change as soon as a file is saved, install `watchexec` and run:

    watchexec --restart --watch src --watch static --watch Cargo.toml \
      cargo run -- --livereload --viewer user

This rebuilds and restarts the server, then the open pages reload themselves.

### Keeping a test catalogue

The made-up catalogue starts again from its original state with the server. To
keep your changes, use a file:

    cargo run -- --viewer lucas --db dev.db

It is created if needed, with only the homes in it.
Deleting `dev.db*` starts anew.
Also works with `watchexec`, and with the login below:
people then stay logged in when the server restarts.

### Login and OpenID Connect providers

Any OpenID Connect provider should work. It must know this site, with the
address `https://catalogue.example.org/auth/callback` to come back to, and
allow the scopes `openid`, `profile` and `groups`. Then:

    catalogue \
      --db catalogue.db \
      --url https://catalogue.example.org \
      --issuer https://auth.example.org \
      --client-secret-file secret

Everyone that the provider accepts can log in, for 7 days.
Their name is the `preferred_username` given by the provider,
and their groups are its `groups`.
If it puts them elsewhere, say where with `--groups-claim`; then the site
doesn't ask for the scope `groups`.
A group whose name has spaces, or one of `/:()"`, is ignored, and the log says so.

Users must not be able to choose their own `preferred_username`, or they could
take the name of someone else.

While someone uses the site, it asks the provider about them again every 15
minutes, without them noticing.
So a change in their groups has an effect soon,
and if their account is closed, they are logged out.
This needs a refresh token:

- Some providers always give one. Others only do it for the scope
  `offline_access`, so allow it too. The site asks for it if the provider says
  that it exists.
- Without one, groups only change at the next login. The log says so.
- These tokens are in the database, and so in its copies. They are only useful
  with the secret of the site.

If there is a reverse proxy in front of the site,
it must keep the headers `Host` and `Origin`.

To try the login locally, start a fake provider,
where anyone can log in as anyone:

    echo '[{sub: "1", preferred_username: lucas, groups: [cinema]}]' \
      > users.yaml
    echo anything > secret
    uvx --with 'authlib<1.10' oidc-provider-mock==0.4.8 --port 9400 \
      --user-claims-file users.yaml

And in another terminal:

    cargo run -- --url http://localhost:8080 --issuer http://localhost:9400 \
      --client-secret-file secret

Then open <http://localhost:8080>, and log in as `1`.

### Commands

- `cargo test`: run the tests. They only cover formulas, queries, imports, who
  can change what, and `src/web/database.rs`, on purpose.
- `cargo clippy --all-targets`: check the code
- `cargo fmt`: format it
- `nix develop`: a shell with all these tools
- `nix fmt`: format the Nix files

### Warning

`rusqlite` is not the latest version, because `tower-sessions-rusqlite-store`,
which stores the sessions, needs this one.
