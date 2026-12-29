# How queries are run

The rules are in [semantics.md](semantics.md). This is how `src/engine/` applies
them.

## The graph

The catalogue is kept in memory, in `Graph`: all the objects, what is tagged
with what, and who is in which group. Only the descriptions stay in the
database, which remains the only place where things are saved.

The graph never changes. After each change in the catalogue, a new one is read
from the database, and replaces it at the moment when the change is saved. This
is in `src/web/database.rs`. So a page always sees the graph and the database in
the same state. There is also a new one each day, for conditions like
`after:30d`.

So if another program changes the database, restart the site. Otherwise, the
site only sees it after the next change made there, or the next day.

Pages are made from the graph too, through `src/viewer/`. What someone can read
is decided in one place, `src/engine/view.rs`.

Changes are checked against the graph, then saved in the database, by
`src/editor.rs`. The graph doesn't follow them until the end, so the editor
remembers what it has added, for example to put a new tag on a new bookmark.

## Running a formula

A formula is run for someone, among what they can read. Each part of it gives a
set of objects:

- `a and b`, `a or b`: what is in both sets, or in any of them;
- `not a`: all that they can read, except this set;
- `child:C`: what is tagged with C, or the results of C if it's a query;
- `under:C`: the same, then the children of each tag and open query found, until
  there is nothing new;
- the others, like `kind:tag`: all the objects are checked one by one.

Most conditions don't depend on the results of saved queries: only `child:` and
`under:` can, when there is a query on their way. What satisfies the others is
found before running the formula, and only once for all the queries of the same
owner.

## Saved queries

The results of a saved query depend on its owner, but not on who is looking. So
they are all computed in advance, when the graph is loaded. Then a search only
has one formula to run: its own.

Saved queries can depend on each other, even in a loop. So we start with no
result for any, and run them all again and again, until nothing changes.

This isn't enough if there is a `not` in a loop, because adding a result to one
query can remove one from another. So we compute two versions of the results:
those that are **certain**, and those that are **possible**. For what is inside
a `not`, each one uses the other:

1. At first, nothing is certain.
2. What is possible: exclude only what is certain.
3. What is certain: exclude all that is possible.
4. Start again from 2, until nothing changes.

What is possible but not certain is undecided. This is the *alternating
fixpoint* of Van Gelder, in `src/engine/results.rs`.

## Finding what contains an object

The page of an object shows the tags that it inherits, and the queries that it
matches. For the queries, their results are already known. For the tags,
`src/viewer/inclusions.rs` goes up from the object: through its tags, and
through the open queries that have it in their results.

## How fast it is

Measured in December 2026, on a laptop, with 5,000 bookmarks, 200 tags and 40
queries: a page takes about 3 ms, even with a search. Adding a bookmark takes
about 16 ms, including the page that follows. More than half is to read the
catalogue again from the database.

With more bookmarks, and more tags and queries too:

| Bookmarks | Memory        | A page        | Adding a bookmark |
|-----------|---------------|---------------|-------------------|
| 5,000     | 25 to 30 MB   | 2 to 3 ms     | 16 to 24 ms       |
| 20,000    | 50 to 80 MB   | 5 to 7 ms     | 70 ms             |
| 100,000   | 170 to 235 MB | 20 to 30 ms   | 440 ms            |
| 500,000   | 0.7 to 1.2 GB | 120 to 260 ms | 2.7 s             |

This is the memory of the whole program: about 1.5 KB for each object, and more
during a change, when there are two graphs.
