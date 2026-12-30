<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->

# Catalogue

A collaborative online bookmark index.
A limited set of identified users contribute shared bookmarks,
and refine the global hierarchy together.

![Screenshot of the live app](docs/screenshot.png?raw=true "Screenshot of the live app")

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

- To read more about the model behind the app, see [Model](docs/model.md).
- To learn more about how the code is structured and 
  how to run it locally, see [Development](docs/development.md).
- To see how to deploy it, see [Deployment](docs/deployment.md).

## License


Licensed under the GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`).
See [LICENSE](LICENSE).

---

## Todo

- [ ] Narrowing the current view by tags.
- [ ] More query components: `is-tagged:`, `over:`, `parent:`.
- [ ] Ability to use the search as a fast navigation:
      typing a tag or query name brings you to their page directly.
- [ ] Snapshots: either full HTML archive, or its reader version.
- [ ] Full-text search:
  - [ ] On object titles and descriptions for a start
  - [ ] On snapshots
- [ ] Linters and automated jobs. See [Maintenance](docs/maintenance.md).
