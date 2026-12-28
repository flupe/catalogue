# Finding what contains an object, faster

The page of an object shows the tags that it inherits and the queries that it
matches. This describes a faster way to find them, which is **not implemented**.
The rules are in [semantics.md](semantics.md).

## What we do now

`src/viewer/inclusions.rs` runs every query that the viewer can see, one by one,
and checks if the object is in the results. Then it climbs from the object
through the tags, and through the open queries that contain what it has reached.

Climbing is almost free. Nearly all the time goes to computing full results, to
only look for a few objects in them.

## The idea

Ask the question in the other direction: not "what are the results of Q?", but
"is x a result of Q?". For a single object x, each condition is cheap:

- `kind:`, `url:`, `after:`, `owned-by:`, etc. only look at x.
- `child:T` asks if x is tagged with T.
- `child:Q` asks if x is a result of Q: the same question, for another query.
- `under:C` asks if C is somewhere above x.

No condition depends on what x contains. So the answer only depends on x and on
what is above it, never on the rest of the catalogue.

## The algorithm

1. Collect all that could be above x: its tags, the open queries, and the tags
   above these. Having too many is fine, but none can be missing. Ignore the
   permissions here.
2. Load the queries that the viewer can see, and all those they depend on, as
   the engine does. Remove the malformed ones.
3. For each object y of step 1 (and x itself) and each query Q, there is one
   unknown: "is y a result of Q?". With 10 objects and 40 queries, that's 400.
4. Start with "no" everywhere. Evaluate the formula of each Q on each y that its
   owner can read, using the current answers, until nothing changes. For
   `under:C`, climb from y to C, from the point of view of the owner of Q:
   through tags, and through open queries that contain what was reached.
5. If a loop may go through a `not`, use the alternating rounds of
   `src/engine/run.rs`, on these unknowns: what is certain excludes only what is
   not possible, and the other way around.
6. The queries that match are those with a certain "yes" for x. The inherited
   tags are found by climbing from x, from the point of view of the viewer.

The time then depends on the number of queries and of things above x, and hardly
on the number of bookmarks. It should be a few milliseconds, but this is a
guess: nothing was measured.

## Why not now

It's fast enough. With 5,000 bookmarks, 200 tags and 40 queries, a page takes
about 70 ms, and 100 ms if one query contradicts itself (measured in December
2026). The current version is short, and reuses the engine as it is.

It's worth doing when these pages feel slow. The time grows with the number of
queries, and with the size of their results.

## Challenges

- **Two implementations of the semantics.** The engine evaluates formulas in
  SQL, and this would do it in Rust. They must always agree, including on
  details like how `url:` compares addresses, or what `after:30d` means.
- **Points of view.** What is above y depends on who is asking, since tags and
  queries are only opened by those who can read them. So each owner of a query
  has their own climb, and a result can depend on things that the viewer can't
  see. These must not be displayed.
- **Loops.** Climbing depends on the results of open queries, which depend on
  climbing. With a `not`, evaluating until nothing changes isn't enough, hence
  step 5.
- **Malformed queries** have no results, even for `not under:something`. They
  must be found first, exactly as the engine does.
- **Tests.** The one in `src/viewer/inclusions.rs` already compares both
  directions on the sample catalogue. It would need more loops, contradictions
  and private objects, or random catalogues.

## A smaller step

All the queries could run in a single search, so that what they share is only
computed once. This reuses the engine, but still computes every result. Also, a
single query that may loop would send all the others through the slower rounds,
unless they are kept apart. The other direction removes the cause instead.
