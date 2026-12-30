# Semantics of queries

What the results of a query are. This is what `src/engine/` implements, and its
tests are the examples below.

## Point of view

Everything is relative to a person P (a user or a group).
P only knows the objects that P can read.

- The formula of a *saved* query is evaluated from the point of view of its **owner**.
- A search is evaluated from the point of view of the person searching.
- What is displayed is then limited to what the viewer can read.

## Open and closed queries

Placing a query under a tag always places the query itself there. Its owner
chooses whether its results are placed there too:

- A **closed** query is only filed under its tags. This is the default. For
  example `recent := under:movies and after:30d`, tagged with `movies`: it's
  there because it's about movies, and says nothing new about its results.
- An **open** query also puts its results under its tags. For example
  `imdb := url:imdb.com`, tagged with `movies`: everything from IMDb is then
  under `movies`.

This only matters when `under:` meets the query on its way. A formula that names
a query always gets its results, open or closed.

## Rules

`results(Q)` are the objects that the owner of Q can read, and that satisfy the
formula of Q.

From the point of view of P, among the objects that P can read:

- x is a **child** of a tag T if x is tagged with T.
- x is a **child** of a query Q if x is in `results(Q)`.
- x is **under** C if x is a child of C, or a child of a tag or *open* query
  that is itself under C.
- x is **under** a formula, like in `under:(kind:tag)`, if x satisfies it, or is
  a child of a tag or *open* query that is itself under it. It's the same as
  `under:Q`, where Q is a query of P that has this formula.

`child:C` and `under:C` mean exactly this:

| | Closed query Q | Open query Q |
|---|---|---|
| `child:Q` | its results | its results |
| `under:Q` | its results, and what is under them | the same |
| `child:T`, Q being tagged with T | Q | Q |
| `under:T`, Q being tagged with T | Q | Q, and what is under Q |

Only what follows from these rules is true. So `foo := under:foo` has no
results: nothing justifies adding one.

## Loops

Queries can depend on each other in a loop, by naming each other, or because
`under:` meets an open query.

Without `not` in the loop, there is nothing special. For example, these two both
contain everything from both sites:

- `a := url:imdb.com or child:b`
- `b := url:letterboxd.com or child:a`

If the loop goes through a `not`, a formula can contradict itself. For each
object, there are then three possible outcomes:

- it is a result;
- it is not a result;
- it is **undecided**: whether it's a result depends on it not being one.

An undecided object is not displayed as a result. The interface reports it
separately.

### Examples

Take three bookmarks: Alien, Brazil and Casablanca. Only Alien is tagged with
`movies`. Each example is separate from the others.

**A query that excludes itself.** `foo := not under:foo`

If Brazil is a result of `foo`, then it is in `foo`, so it must not be a result.
If it isn't a result, then it must be one. So Brazil is undecided, and so is
everything else. `foo` has no results.

**A query that only includes itself.** `foo := under:foo`

Nothing justifies adding Brazil to `foo`, so it is not a result. `foo` has no
results, and nothing is undecided.

**A query that excludes the tag it is placed under.**
`other := kind:bookmark and not under:movies`, tagged with `movies`

- If `other` is closed, there is no loop. Brazil and Casablanca are its results,
  and they are not under `movies`.
- If `other` is open, Alien is still not a result, since it is tagged with
  `movies` whatever `other` contains. But if Brazil is a result, then it is
  under `movies` through `other`, so it must not be a result. Brazil is
  undecided, and so is Casablanca.

**The same with `child:`.**
`other := kind:bookmark and not child:movies`, tagged with `movies`, and open

Brazil and Casablanca are results. This puts them under `movies`, but they are
still not children of it, so there is no contradiction. More generally,
`child:TAG` only depends on taggings, so it never causes a contradiction.

**Two queries that exclude each other.**
`p := url:brazil.org and not child:q`, and
`q := url:brazil.org and not child:p`

Brazil could be a result of `p` and not `q`, or of `q` and not `p`. Nothing says
which, so it is undecided in both.

### Properties

"Undecided" carries over: if x is undecided in `foo`, it's also undecided in
`not under:foo`. A contradiction only affects the objects concerned, for the
people whose point of view includes it. The outcome never depends on the order
in which things were created.

This is known as the *well-founded semantics* of logic programs (Van Gelder,
Ross and Schlipf).

As usual with three values, `f or not f` may be undecided. But `not not f` is
the same as `f`, and `not (f and g)` the same as `not f or not g`.

## Malformed formulas

A formula is malformed if it mentions:

- something that doesn't exist, or that its owner can't read (these must not be
  distinguishable), or
- a malformed query.

A malformed query has no results. Placed under a tag, it adds nothing, even if
it's open. Since formulas mentioning it are malformed too, `not under:malformed`
doesn't return everything. Mentioning oneself, or each other, is not malformed.
