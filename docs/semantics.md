# Semantics of queries

This is what `src/engine.rs` implements. Its tests are the examples below.

## Point of view

Everything is relative to a person P (a user or a group). P only knows the
objects that P can read.

- The formula of a saved query is evaluated from the point of view of its
  **owner**.
- A search is evaluated from the point of view of the person searching.
- What is displayed is then limited to what the viewer can read.

## Rules

`results(Q)` are the objects that the owner of Q can read, and that satisfy the
formula of Q.

From the point of view of P, among the objects that P can read:

- x is a **child** of a query Q if x is in `results(Q)`.
- x is a **child** of a tag T if x is tagged with T.
- x is **under** C if x is a child of C, or if x is under a child of C.

`child:C` and `under:C` mean exactly this. If a query is tagged with T, its
results are therefore under T, but they are not children of T. If one of these
results is a tag or a query, its contents are under T too.

Only what follows from these rules is true. So `foo := under:foo` has no
results: nothing justifies adding one.

## Contradictions

A formula can depend on its own results. For each object, there are three
possible outcomes:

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

- Alien is tagged with `movies`, whatever `other` contains. It is not a result.
- If Brazil is a result, then it is under `movies` through `other`, so it must
  not be a result. Brazil is undecided, and so is Casablanca.

**The same with `child:`.**
`other := kind:bookmark and not child:movies`, tagged with `movies`

Brazil and Casablanca are results. This puts them under `movies`, but they are
still not children of it, so there is no contradiction. More generally,
`child:TAG` only depends on taggings, so it never causes a contradiction.

**Two queries that exclude each other.**
`p := kind:bookmark and not under:b`, tagged with `a`, and
`q := kind:bookmark and not under:a`, tagged with `b`

Brazil could be a result of `p` and not `q`, or of `q` and not `p`. Nothing says
which, so it is undecided in both.

### Properties

"Undecided" carries over: if x is undecided in `foo`, it's also undecided in
`not under:foo`. A contradiction only affects the objects concerned, for the
people whose point of view includes it. Without `not`, nothing is ever
undecided. The outcome never depends on the order in which things were created.

This is known as the *well-founded semantics* of logic programs (Van Gelder,
Ross and Schlipf), computed here with an *alternating fixpoint*.

As usual with three values, `f or not f` may be undecided. But `not not f` is
the same as `f`, and `not (f and g)` the same as `not f or not g`.

## Malformed formulas

A formula is malformed if it mentions:

- something that doesn't exist, or that its owner can't read (these must not be
  distinguishable), or
- a malformed query.

A malformed query has no results. Placed under a tag, it adds nothing. Since
formulas mentioning it are malformed too, `not under:malformed` doesn't return
everything. Mentioning oneself, or each other, is not malformed.
