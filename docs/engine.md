# How queries are run

The rules are in [semantics.md](semantics.md). This is how `src/engine/` applies
them.

## The graph

The catalogue is kept in memory, in `Graph`: all the objects, what is tagged
with what, and who is in which group. Only the descriptions stay in the
database, which remains the only place where things are saved.

The graph also has indexes: for example, the set of objects that each person or
group can read, or the bookmarks of each domain. So nothing needs to look at all
the objects one by one.

Everything is read when the site starts. Then, for each change:

1. the functions of `src/store/` save it, and remember which rows they touched;
2. these rows are read again from the database;
3. the graph is locked, the change is confirmed in the database, and the graph
   replaces the same rows, then runs the saved queries again.

The first loading uses the same code as step 3, in `src/engine/load.rs`: it's a
change where everything is new. Tests compare the graph after each kind of
change with one that has just been loaded.

A page locks the graph while it's made, but only against changes, so it sees the
graph and the database in the same state. This is in `src/web/database.rs`.
Everything is loaded again each day, for conditions like `after:30d`, or if an
update fails in the middle.

So if another program changes the database, restart the site. Otherwise, the
site only sees it the next day.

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
- `under:(a)`: the set of a, then the children in the same way;
- the others, like `kind:tag`: a set that the graph already has, or a few of
  its indexes, for addresses and dates.

Most conditions don't depend on the results of saved queries: only `child:` and
`under:` can, when there is a query on their way. What satisfies the others is
found before running the formula, and only once for all the queries of the same
owner.

## Saved queries

The results of a saved query depend on its owner, but not on who is looking. So
they are all computed in advance, after each change. Then a search only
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

Measured in December 2026, on a laptop, with more tags and queries when there
are more bookmarks: from 200 tags and 40 queries, to 5,000 tags and 200 queries.

| Bookmarks | Memory | A page        | Adding a bookmark | Start  |
|-----------|--------|---------------|-------------------|--------|
| 5,000     | 20 MB  | under 1 ms    | 3 ms              | 0.03 s |
| 20,000    | 35 MB  | 1 to 5 ms     | 3 ms              | 0.06 s |
| 100,000   | 125 MB | 5 to 20 ms    | 20 ms             | 0.3 s  |
| 500,000   | 560 MB | 12 to 150 ms  | 94 ms             | 1.6 s  |

Adding a bookmark includes the page that follows. The slowest pages are those of
large tags, and searches with many results, because these are sorted by date.
Memory is for the whole program: about 1 KB for each object.
