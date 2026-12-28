# Finding what contains an object

The page of an object shows the tags that it inherits and the queries that it
matches. The rules are in [semantics.md](semantics.md). They go down, from a tag
to what is under it, and here we need to go up.

## The idea

Whether an object x is a result of a query only depends on x, and on what is
above it:

- `kind:`, `url:`, `after:`, `owned-by:`, etc. only look at x.
- `child:C` asks if x is directly in C.
- `under:C` asks if C is somewhere above x.

What x contains doesn't matter, and neither does the rest of the catalogue. So
we can run the queries as if nothing else existed.

## The algorithm

1. `all_above`, in `src/engine/mod.rs`, collects x and all that may be above it:
   its tags, every open query, and the tags above these. This ignores the
   permissions. Having too many is fine, but none can be missing. It's usually a
   few dozen objects.
2. `search_among` runs a query with the usual engine, but adds "and it's one of
   these" wherever the SQL lists objects. The saved queries that it depends on
   are limited in the same way.
3. `src/viewer/inclusions.rs` does this for each query that the viewer can see,
   then climbs from x: through the tags, and through the open queries that
   contain what was reached.

The rules are only implemented once, in the engine. So loops, contradictions,
malformed queries and points of view need nothing special.

## Why it's exact

Take the smallest set that contains x, and with each object, all that may
contain it. When the engine decides if y is in a query, for a y of this set, it
only looks at y and at what may contain it, which is in the set too. So what is
outside is never used. The test `search_among_is_exact` compares both ways on
random catalogues, with loops and contradictions.

## How fast it is

With 5,000 bookmarks, 200 tags and 40 queries, the page of an object takes 11
ms, of which 7 are for the tree and the rest. Running the queries in full took
67 ms (measured in December 2026).

The time still grows with the number of queries that the viewer can see, since
each one is a separate search. If that becomes slow, they could all run in a
single one, except those that may loop.
