# Catalogue

A collaborative online bookmark index. Collaborative in the sense that a limited
set of identified users contribute shared bookmarks.

## Goals

- Maintain a classification of links, especially for things that are hard to
  find.
- Powerful tag hierarchy: a bookmark can appear at many places in it.
- See each other's bookmarks, and filter by user.
- Some form of query system.
- Freeform notes on bookmarks: where I found this link, why I'm adding it, etc.
- Possibly save snapshots of links.
- Can be visited from the outside, read-only: visitors see public objects only.
- Very light, minimal UI.

Scale: a handful of users, thousands of links.

Non-goals: this is not a social network, and has very few or no social features.

Maybe later: a newsboard, to discover new links in some categories.

## Model

There are three kinds of objects: **bookmarks**, **tags** and **queries**. Any
object can be tagged, including tags and queries. A **tagging** is the link
between a tag and an object.

### Persons

The subjects of permissions:

- A user, e.g. `~lucas` or `~peio`.
- A named group, e.g. `@cinema`. Groups and their members are managed by the
  external auth system.
- `users`: every signed-in user.
- `public`: everyone, including anonymous visitors.
- An anonymous group: a list of users and named groups, written directly on an
  object. This allows sharing with someone quickly, without going through the
  auth system. It can only be a reader, never an owner.

Only `users` and `public` have no prefix, like `me` in formulas. So a user or a
group from the auth system can have any of these names, without confusion.

### Permissions

Every object has:

- An **owner**: who can edit it, including its permissions. Owning a tag also
  allows tagging things with it.
- A **reader**: who can see it, in addition to its owner.

Rules:

- Who can read is always owner + reader. A private object has no reader besides
  its owner.
- Editing always requires being signed in. So an object owned by `public` is
  readable by everyone, and editable by any signed-in user.
- An owner can give an object to a group they belong to. For example, Peio can
  make `~peio/movies` public property: it becomes `public/movies`, provided
  that this tag doesn't exist yet.

Objects have a unique internal id, which is what references use, so they survive
a change of key or owner. However, giving a query to a group can change its
results, since it then runs with what the group can read.

Every object also records its creation date and the user who created it.
The creator is informative (e.g. to filter by user), and grants no permission.

Someone could hijack or delete a shared object, since all its owners can edit
its permissions. We rely on the good faith of the handful of people using the
service. We can add an admin group later if this becomes a problem.

### Bookmark

- a URL
- a title: one line of freeform text
- a description, in Markdown
- archived versions (optional), readable by whoever can read the bookmark
- owner, reader, creator, creation date

Bookmarks are not identified by their URL: several bookmarks can have the same
one. See [Several bookmarks for one URL](#several-bookmarks-for-one-url).

### Tag

- a key: a short name, can change. It contains letters (accents included),
  digits, and any of `-` `_` `.` `#`. Case is ignored.
- a title: the readable name, can change
- a description, in Markdown
- owner, reader, creator, creation date

Keys are unique per owner, and a tag is displayed as `owner/key`. For example:

| Tag | Who can read | Who can edit and use it |
|---|---|---|
| `~lucas/compsci` | lucas, plus its reader | lucas |
| `users/compsci` | signed-in users, plus reader | signed-in users |
| `public/compsci` | everyone | signed-in users |

- `~lucas/videos`, with no reader: a private tag, nobody else can see it.
- `~peio/movies`, with reader `public`: anyone can browse Peio's selection,
  only Peio can add to it.

### Query

A saved filter over objects (bookmarks, tags and queries).

- a key: a short name, like for tags. Tags and queries share the same names: one
  owner can't have a tag and a query with the same key, so `owner/key` is never
  ambiguous.
- a title
- a description, in Markdown
- a formula, see [Query language](#query-language)
- open or closed (the default): whether its results also belong to its tags
- owner, reader, creator, creation date

Queries can be tagged, so they can be placed anywhere in the hierarchy, like a
document that lists more objects. Nothing can be tagged *with* a query.

### Tagging

- a tag
- a target: a bookmark, tag or query
- creator, creation date

Rules:

- There is at most one tagging per (tag, target) pair.
- To create one, you must be an owner of the tag and able to read the target.
  In particular, you can tag bookmarks that you don't own.
- To remove one, you must be an owner of the tag.
- It has no permissions of its own: you see it if you can read both the tag and
  the target.
- If the tag or the target is deleted, the tagging is trashed. Deleted objects
  can be restored by their owners, and their taggings come back with them.
- If its creator only loses access to the target, the tagging is kept, but they
  no longer see it.

## Behaviour

### Hierarchy

- Tagging a tag means containment: if `sqlite` is tagged with `databases`,
  everything under `sqlite` is also under `databases`.
- A tag can have several parents, so this is a graph and not a tree. Cycles are
  allowed, and must be handled when browsing.
- Everyone sees their own version of the hierarchy (contents and counts), built
  only from what they can read. Something reachable only through a tag you can't
  see doesn't appear there for you.
- The page of an object shows its tags, those that it inherits from them (except
  homes), and the queries that it matches.
- Anyone can organise shared tags their own way, by tagging them with their own
  tags.
- Whoever can add to a tag also adds to everything above it. If Peio puts
  `public/sci-fi` under `~peio/movies`, any signed-in user can make things
  appear under `~peio/movies`.

### Homes

The hierarchy of each owner starts at their home: the tag `~lucas/home` for
Lucas, `@cinema/home` for a group, `users/home` and `public/home`.

- They are ordinary tags, which the site recognises by their key. Only tags can
  use it.
- When someone logs in, the site creates their home and those of their groups,
  if they are missing. Only their owner can see them, unless they add readers.
- A home can't be deleted, and keeps its key and owner.
- The name of a user or group is a link to their home, if you can see it.
- Beside each page, except forms, a tree shows the tags and queries inside each
  home that you can see: yours, then those of your groups, then those of others.
  On phones, it is only on the home page.
- The home page has a link to what you own but isn't in your home, at any depth.
  For bookmarks only, this is the same as searching for
  `kind:bookmark owned-by:me not under:home`.

### Queries

- A query runs with the permissions of its owner, then its results are filtered
  by what the viewer can read. If the owner is a group, it runs with what the
  group itself can read, not with what the member who wrote it can read.
- The tags and queries mentioned in a formula are looked up from the point of
  view of the query's owner. One that the owner can't read doesn't exist for
  them, so a formula that mentions it is malformed, exactly as if the name had
  a typo. For example `~lucas/secret` means something in a query owned by
  `~lucas`, but not in one owned by `public`.
- A malformed query returns nothing, and its error doesn't reveal whether the
  tag exists. A valid query can become malformed, if its owner loses access to
  something it mentions, or if that is deleted.
- A mentioned query still runs with the permissions of its own owner. Its
  results are then filtered by what the owner of the mentioning query can read.
- Queries can mention each other in a loop, or mention themselves. See
  [Contradictory queries](#contradictory-queries).
- Placing a query under a tag files the query there. Its results are only placed
  there too if the query is **open**. For example `recent`, everything recent
  under `movies`, is filed under `movies` and stays closed. But an open query
  for everything from `imdb.com`, placed under `movies`, makes it all movies.
  The interface shows which elements were tagged directly, and which come from a
  query.
- If a formula mentions a tag or query that the viewer can't read, then the
  viewer should not be able to read the entire formula. They however can still
  see its results (the visible ones to them).

### Contradictory queries

The results of an open query are under its tags, so it can contradict itself.
For example "everything not under `movies`", placed under `movies`: its results
are then under `movies`, so they no longer match. Queries that mention each
other can do the same, open or not.

- This is decided for each object separately: it's a result, or not a result, or
  *undecided* if the formula contradicts itself.
- Undecided objects are not results. The interface shows that there are some,
  and lists them.
- The same rule applies to all loops. For example `foo := not under:foo` has no
  results, and everything is undecided.
- Loops without exclusion are fine: "everything under `movies`", open and placed
  under `movies`, just adds nothing new.
- This is not an error when saving, because the loop may involve objects that
  the user can't see. The interface warns when it can.

The precise rules are in [docs/semantics.md](docs/semantics.md).

### Query language

For example:

```
under:movies and not (kind:tag or url:imdb.com)
created-by:me after:30d
```

| Component | Matches |
|---|---|
| `under:TAG` | anything under the tag, at any depth |
| `child:TAG` | anything tagged with the tag |
| `under:QUERY` | the results of the query, and anything under them |
| `child:QUERY` | the results of the query |
| `kind:KIND` | bookmarks, tags or queries |
| `url:PREFIX` | bookmarks by domain and optional path |
| `before:DATE`, `after:DATE` | creation date of the object |
| `created-by:PERSON` | creator of the object |
| `owned-by:PERSON` | exact owner of the object |
| `readable-by:PERSON` | what the person can actually read |
| `not Q`, `Q and Q`, `Q or Q` | logical connectors, with parentheses |

- The results of an open query placed under a tag are matched by `under:TAG`,
  but not by `child:TAG`. Those of a closed query are matched by neither.
- `url:example.org` includes subdomains. A path can be added, e.g.
  `url:github.com/sqlite`.
- A DATE is `2026-12-25`, `25/12/2026`, or an age: `30d`, `6m` or `1y`. The day
  itself is not included.
- `not` binds tightest, then `and`, then `or`. A space means `and`.
- `movies` alone means your own tag or query if you have one, and otherwise
  `public/movies`. The full name is used once the query is saved.
- A value with spaces or parentheses must be quoted, e.g. `url:"x.org/a_(b)"`.
- `owned-by:~lucas` doesn't include what their groups own.
- `readable-by:~peio` includes public objects.
- `me` can be used as a PERSON. It is replaced by the actual user when the query
  is saved.
- Sorting and limits are display settings, not part of the formula.
- Later: `has-snapshot`, for bookmarks that have been saved.
- Later: fulltext search, as one more component. It must be a yes/no condition;
  relevance only affects the order.

### Search page

- A search is an unsaved query, which runs as the current user. It can be saved
  as a query.
- Anonymous visitors can't search, since anyone could keep the server busy with
  slow formulas. They can still browse, and see the results of saved queries.
- The interface can offer controls that modify the formula, e.g. a select box
  for `kind:`.

### Maintenance

Separate from queries: a kind of linter, running periodic background jobs, which
suggests cleanups (untagged bookmarks, duplicate URLs, malformed or
contradictory queries, etc). The query language doesn't get filters that are
only useful for this.

What Wikipedia and others do, and what we could take from it, is in
[docs/maintenance.md](docs/maintenance.md).

### Several bookmarks for one URL

- The page of a bookmark also shows its other versions: the bookmarks with the
  same URL that you can read, each with its title, tags and description.
- In lists, a bookmark that has several versions says how many.
- When adding a URL that you can already see, the interface says so, and offers
  to tag the existing bookmark or to create your own.
- Filters look at each bookmark separately. Results with the same URL are then
  displayed together.
- You can merge bookmarks if you own all of them. The interface warns if this
  would show something to more people.
- If someone deletes or hides a bookmark that you tagged, you lose access to it.
  To avoid that, you can make your own copy.
- We trust users to delete a bookmark only when they really want it gone for
  everyone. To remove it from your own hierarchy, untag it instead.

### Editing at the same time

If someone changes an object while you are editing it, nothing is saved at
first. The form comes back with what you typed, and shows what is different now.
You can then adapt it, or save again to replace their changes.

### Visibility of new bookmarks

Tagging a bookmark with a private tag doesn't make the bookmark private.
The form for adding a bookmark must show clearly who will be able to read it. By
default, this is everyone signed in.

## Adding the current page

The page "Add a bookmark" has a link to drag to the bookmarks bar. Clicking it
on any page opens the form in a new tab, filled with its address and title. It's
a bookmarklet: a bookmark with a small script instead of an address. A few sites
prevent it from opening a tab.

## Importing bookmarks

The page "Add a bookmark" has a link to import those of a browser, from the HTML
file that all browsers can export. It first shows what the file contains, then:

- Everything goes in a tag, `imported` by default. Only you can see it, unless
  you decide otherwise.
- Folders become tags, inside each other as they were. A tag that you already
  have with the same name is used, and stays where it is. If two folders have
  the same name, the second is named after the folder that contains it, like
  `work-news`.
- Bookmarks keep their date, and their tags if the file has them.
- An address that you can already see isn't added again: it's only tagged. So
  importing a newer file only adds what is new.

## Deployment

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

The provider must know the site too: see below for [Kanidm](#with-kanidm) and
[Authelia](#with-authelia), and [Login](#login) for what others need.
`nix flake check` tries both in virtual machines: it installs the site with
nginx and the provider, logs in, and changes groups.

### With Kanidm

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

- The issuer ends with the name of the application, which is also
  `oidc.clientId`.
- Only the members of `catalogue_users` can log in.
- **Use `prefer-short-username` before the first login.** Without it, names have
  a domain, like `~lucas@auth.example.org`. Changing it later makes everyone
  somebody new, who doesn't own what they had.
- `update-claim-map` takes the name of a group in Kanidm, then its name on the
  site. The site doesn't see the other groups. Without `groupsClaim`, it would
  ask for the scope `groups`, where Kanidm puts all of them, each one twice: as
  an identifier, and as a name with a domain.
- There is no need for `offline_access`: Kanidm always gives a refresh token. It
  works for 16 hours, and is replaced each time the site uses it. So someone who
  doesn't come back for 16 hours must log in again. For 7 days, like our
  sessions:

      kanidm system oauth2 set-refresh-token-expiry catalogue 604800

- Someone who logs out of Kanidm is also logged out of the site, at most 15
  minutes later.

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

- The user `kanidm` must be able to read `basicSecretFile`. If the site is on
  the same machine, both can use the same file.
- The members of these groups are set again each time Kanidm starts. To manage
  them with the command `kanidm` instead, add `overwriteMembers = false` to each
  group.
- There is no option for `set-refresh-token-expiry`: use the command, once.

### With Authelia

On NixOS:

```nix
services.authelia.instances.main.settings.identity_providers.oidc.clients = [{
  client_id = "catalogue";
  # From: authelia crypto hash generate pbkdf2 --random
  client_secret = "$pbkdf2-sha512$...";
  redirect_uris = [ "https://catalogue.example.org/auth/callback" ];
  scopes = [ "openid" "profile" "groups" "offline_access" ];
  grant_types = [ "authorization_code" "refresh_token" ];
  authorization_policy = "one_factor";
}];
```

This command prints the secret, for `clientSecretFile`, and its hash. The issuer
is the address of Authelia, like `https://auth.example.org`.
Because of `offline_access`, Authelia asks people if they agree at each login.

### Backups

Everything is in the database. While the site is running, don't copy this file
directly, because the last changes may be in the one beside it. Ask SQLite, as
root:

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

- With `sftp`, root needs an SSH key that the other machine accepts. `restic`
  has many other kinds of repositories.
- `systemctl start restic-backups-catalogue` makes a copy now, and
  `restic-catalogue snapshots` lists them.
- To go back to the last one, as root:

      restic-catalogue restore latest --target /tmp/restored
      systemctl stop catalogue
      cd /var/lib/catalogue
      rm -f catalogue.db-wal catalogue.db-shm
      cp /tmp/restored/var/backup/catalogue/catalogue.db catalogue.db
      systemctl start catalogue

Try this once before you need it.

## Development

The pages are made by the server. The only JavaScript is for suggestions while
typing, to resize the tree, and to remember which of its folders are open.
Everything works without it. Queries are run by SQLite at each request, and
browsers only keep the files of `static/`.

To try the site with a made-up catalogue, without a login, seen by everyone or
by Lucas (who can also change it, until the server stops):

    cargo run
    cargo run -- --viewer lucas

The other options are described by `cargo run -- --help`.

### Design

The HTML is in `src/web/pages/` and `src/web/forms/`, and the rest in `static/`.
To see each change as soon as a file is saved, install `watchexec` and run:

    watchexec --restart --watch src --watch static --watch Cargo.toml \
      cargo run -- --livereload --viewer lucas

This rebuilds and restarts the server, then the open pages reload themselves.

### Keeping a test catalogue

The made-up catalogue starts again from its original state with the server. To
keep your changes, use a file:

    cargo run -- --viewer lucas --db dev.db

It is created if needed, with only the homes in it. Git ignores it, and
deleting `dev.db*` starts again. This also works with `watchexec`, and with the
login below: people then stay logged in when the server restarts.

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

From the core to the pages:

- `src/model/`: objects, persons and names
- `src/formula/`: the query language
- `migrations/`: the tables of the database
- `src/store/`: opens the database, reads and writes objects, and says who can
  read what
- `src/engine/`: finds the results of queries, by translating them to SQL
- `src/viewer/`: what someone can see. Pages read everything through it.
- `src/import/`: adds the bookmarks exported by a browser
- `src/editor.rs`: what someone can change. All changes go through it.
- `src/web/`: the site
  - `routes.rs`: what answers each address
  - `visitor.rs`: who is asking, and how to answer them
  - `pages/` and `forms/`: their HTML, and reading what was typed
  - `actions.rs`: what the forms do
  - `files.rs`: the files of `static/`
  - `place.rs`: the path followed to an object, in its address
  - `suggestions.rs`: what can be suggested while typing
  - `login/`: the login, and its sessions
- `src/main.rs`: the options, and starting the server
- `src/sample.sql`: the made-up catalogue
- `static/`: the style and the JavaScript
- `flake.nix` and `nix/`: the package, the service for NixOS, and its tests

Commands:

- `cargo test`: run the tests. They only cover formulas, queries, imports,
  and who can change what, on purpose.
- `cargo clippy --all-targets`: check the code
- `cargo fmt`: format it
- `nix develop`: a shell with all these tools
- `nix fmt`: format the Nix files

`rusqlite` is not the latest version, because `tower-sessions-rusqlite-store`,
which stores the sessions, needs this one.

## Open questions

- Snapshots: format, and when they are taken.
- When the trash is emptied. For now, deleted objects stay in the database.
- What to do with queries that become malformed when something they mention is
  deleted.
