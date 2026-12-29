# Catalogue

A collaborative online bookmark index.
A limited set of identified users contribute shared bookmarks, and refine the global hierarchy together.

## Goals

- Maintain a classification of links, especially for things that are hard to find.
- Powerful tag hierarchy: a bookmark can appear in many places inside it.
- See each other's bookmarks, and filter by user.
- Some form of query system.
- Freeform notes on bookmarks: where I found this link, why I'm adding it, etc.
- Possibly save snapshots of links.
- Can be visited from the outside, read-only: visitors see public objects only.
- Very light, minimal UI.
- Scale: a handful of users, thousands of links.
- Additional tools that monitor the health of the hierarchies and provide hints for improving it.

## Non-goals

- Not a social network. Hence very few to no social features.
- No user and group auth handling, all delegated to an external OpenID Connect provider.

---

To read more about the model behind the app, see [Model](docs/model.md).
To see how to deploy it, see [Deployment](docs/deployment.md).

## Development

Implemented in Rust. Page rendering is server-side.
Minimal javascript for autocompletion and other (small) UI conveniences.
Everything is saved with SQLite. Queries are run in memory, as explained in
[How queries are run](docs/engine.md). Browsers only cache the files of `static/`.

To try the site with a made-up catalogue, without a login,
seen by everyone or by user (who can also change it, until the server stops):

    cargo run
    cargo run -- --viewer user

The other options are described by `cargo run -- --help`.

### Design

The views for all pages are in `src/web/pages/` and `src/web/forms/`.
Static assets in `static/`.
To see each change as soon as a file is saved, install `watchexec` and run:

    watchexec --restart --watch src --watch static --watch Cargo.toml \
      cargo run -- --livereload --viewer user

This rebuilds and restarts the server, then the open pages reload themselves.

### Keeping a test catalogue

The made-up catalogue starts again from its original state with the server. To
keep your changes, use a file:

    cargo run -- --viewer lucas --db dev.db

It is created if needed, with only the homes in it. Deleting `dev.db*` starts anew.
Also works with `watchexec`, and with the login below: people then stay logged in when the server restarts.

### Login

Any OpenID Connect provider should work. It must know this site, with the
address `https://catalogue.example.org/auth/callback` to come back to, and
allow the scopes `openid`, `profile` and `groups`. Then:

    catalogue --db catalogue.db --url https://catalogue.example.org \
      --issuer https://auth.example.org --client-secret-file secret

Everyone that the provider accepts can log in, for 7 days. Their name is the
`preferred_username` given by the provider, and their groups are its `groups`.
If it puts them elsewhere, say where with `--groups-claim`; then the site
doesn't ask for the scope `groups`. A group whose name has spaces, or one of
`/:()"`, is ignored, and the log says so.

Users must not be able to choose their own `preferred_username`, or they could
take the name of someone else.

While someone uses the site, it asks the provider about them again every 15
minutes, without them noticing. So a change in their groups has an effect soon,
and if their account is closed, they are logged out. This needs a refresh token:

- Some providers always give one. Others only do it for the scope
  `offline_access`, so allow it too. The site asks for it if the provider says
  that it exists.
- Without one, groups only change at the next login. The log says so.
- These tokens are in the database, and so in its copies. They are only useful
  with the secret of the site.

If there is a reverse proxy in front of the site, it must keep the headers
`Host` and `Origin`.

To try the login locally, start a fake provider, where anyone can log in as
anyone:

    echo '[{sub: "1", preferred_username: lucas, groups: [cinema]}]' \
      > users.yaml
    echo anything > secret
    uvx --with 'authlib<1.10' oidc-provider-mock==0.4.8 --port 9400 \
      --user-claims-file users.yaml

And in another terminal:

    cargo run -- --url http://localhost:8080 --issuer http://localhost:9400 \
      --client-secret-file secret

Then open <http://localhost:8080>, and log in as `1`.

### Source code

From the core to the pages:

- `src/model/`: objects, persons and names
- `src/formula/`: the query language
- `migrations/`: the tables of the database
- `src/store/`: opens the database, reads and saves objects
- `src/engine/`: the catalogue in memory, who can read what, and the results of
  queries
- `src/viewer/`: what someone can see. Pages read everything through it.
- `src/import/`: adds the bookmarks exported by a browser
- `src/editor.rs`: what someone can change. All changes go through it.
- `src/web/`: the site
  - `database.rs`: reads and changes, with the catalogue in memory always in the
    same state as the database
  - `routes.rs`: what answers each address
  - `visitor.rs`: who is asking, and how to answer them
  - `pages/` and `forms/`: their HTML, and reading what was typed
  - `actions.rs`: what the forms do
  - `files.rs`: the files of `static/`
  - `place.rs`: the path followed to an object, in its address
  - `suggestions.rs`: what can be suggested while typing
  - `login/`: the login, and its sessions
  - `monitoring.rs`: the metrics for Prometheus
- `src/main.rs`: the options, and starting the server
- `src/sample.sql`: the made-up catalogue
- `static/`: the style and the JavaScript
- `flake.nix` and `nix/`: the package, the service for NixOS, and its test

Commands:

- `cargo test`: run the tests. They only cover formulas, queries, imports, who
  can change what, and `src/web/database.rs`, on purpose.
- `cargo clippy --all-targets`: check the code
- `cargo fmt`: format it
- `nix develop`: a shell with all these tools
- `nix fmt`: format the Nix files

`rusqlite` is not the latest version, because `tower-sessions-rusqlite-store`,
which stores the sessions, needs this one.

## Open questions

- Snapshots: format, and when they are taken.
- If the trash should also be emptied automatically, after some time.
- What to do with queries that become malformed when something they mention is
  deleted.
