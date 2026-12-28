# Keeping the hierarchy tidy

How large collaborative projects keep their categories in order, and what we
could take from them. Nothing here is implemented yet, except the page "Not
filed" and the versions of a bookmark.

## What others do

### Lists of problems, made by scripts

Wikipedia's [database reports][reports] are queries that run every day or week,
each producing a page with a list to go through. Those about categories are
close to our needs:

- *uncategorized* articles, and uncategorized categories;
- *empty* categories, which are deleted if they stay empty for [7 days][cfd];
- categories that *contain themselves*;
- *polluted* categories, which contain pages of the wrong kind.

[Osmose][osmose] does the same for OpenStreetMap, with a severity for each
problem, from 1 to 3.

### Rules about the shape of the hierarchy

- **Only the most specific category.** Something in "Yellow circles" shouldn't
  also be in "Circles": this is called [over-categorization][overcat].
  Otherwise, the general categories fill up, and people stop looking in the
  specific ones.
- **Split what is too large.** Wikipedia calls this [diffusing][diffuse], and
  sets no limit. [Curlie][curlie], a directory of links and so the closest to
  us, finds subcategories helpful from about 20 links, and harmful before.
- **Don't split too much.** Wikipedia advises against
  [subcategories for a single article][diffuse].
- **No loops**, and [merge the categories that mostly overlap][overlap].
- **No "Miscellaneous".** In [Curlie][curlie], such links go to the category
  above.

### Tags that mean the same thing

- Stack Overflow has [synonyms][synonyms]: typing one gives the main one. Users
  suggest them and vote. Tags that are no longer used are deleted.
- On AO3, anyone can invent a tag. Volunteers then go through the new ones, and
  make each one either [official or a synonym][ao3] of an official one.

### Dead links

[InternetArchiveBot][iabot] looks for dead links on more than 300 wikis, and
replaces them with an archived copy. It's harder than it seems: some sites
[block robots][linkrot], so they look dead when they aren't. Others answer that
all is well, but show their home page or an advert.

### Fixing quickly

- [MapRoulette][maproulette] shows *one problem at a time*, to be marked as
  "Fixed" or "Not an issue".
- [Cat-a-lot][catalot], on Wikimedia Commons, moves many selected files to
  another category at once.
- Wikipedia's [structured tasks][structured] suggest a precise change to accept
  or refuse, rather than "this page needs work".

### Moderation

Wikipedia's [edit filters][filters] compare each change with known patterns of
abuse, then log it, warn its author, or refuse it. This is for strangers. We are
a handful of people who trust each other, so we only keep one idea: *warn while
someone is typing*, before the problem exists.

## What this could be for us

A page "To tidy", with the problems found in what you can see and change. Each
has an explanation, a button that fixes it, and "Not a problem", which hides it
for good. Nothing is ever fixed automatically.

### Checks

From the most to the least useful, in my opinion:

| Problem | Suggestion |
|---|---|
| Bookmark without any tag | Tag it |
| Tagged with `movies` and `sci-fi`, itself in `movies` | Remove `movies` |
| More than 20 bookmarks directly in a tag | Split it, see below |
| Addresses that are almost the same | Merge the bookmarks |
| Broken or contradictory query | Edit it |
| Tag that can't be reached from any home | Put it in another tag |
| Empty tag, or with a single bookmark, for a month | Merge or delete it |
| Names that are almost the same: `movie`, `movies` | Merge them |
| Two tags with mostly the same content | Merge them |
| Tags that contain each other | Remove one from the other |
| Dead link | Replace it with an archived copy |

- *Almost the same address*: it only differs by `http` or `https`, `www.`, a
  final slash, or parameters that track visitors, like `utm_source`. For now, we
  only recognise addresses that are exactly the same.
- *Similar names* only count for tags of the same owner: `~peio/movies` next to
  `public/movies` is how the site is meant to be used.

### How to split a large tag

"This is too large" isn't much help. A hint can be more precise, with groups
that already exist among its bookmarks:

- many have another tag in common: "9 of the 34 bookmarks in `movies` are also
  in `~peio/japan`: create `public/japanese-movies`?";
- many come from the same site: this can be an open query, such as
  `url:imdb.com`, which also takes care of the next ones.

### When to run them

All but the last check only read the database. With a few thousand bookmarks,
they can probably run when the page is opened, without the periodic jobs that
the README mentions. This has to be measured.

Dead links are different, and should come last:

- they need a periodic job, which visits every address: slowly, and several
  times over a few days before saying that a link is dead;
- the server would then send requests to addresses chosen by users, so it must
  refuse those of its own network.

## Suggested order

1. The page, with the checks that need no guess: no tag, redundant tag, broken
   query, unreachable tag. "Not a problem" needs a new table.
2. A warning while tagging: "it's already in `movies`, through `sci-fi`".
3. Large tags, with their hints.
4. Merging, for bookmarks then for tags. A button for this is useful by itself.
5. Dead links.

## To decide

- When Lucas says "Not a problem", is it hidden for Peio too? I suggest yes for
  what belongs to `public`, since otherwise everyone goes through the same list.
- Is 20 the right limit for us? It could also be a setting of each tag.
- Should synonyms exist, so that typing `film` gives `movies`? Merging could
  leave one behind.

[reports]: https://en.wikipedia.org/wiki/Wikipedia:Database_reports
[cfd]: https://en.wikipedia.org/wiki/Wikipedia:Categories_for_discussion
[osmose]: https://wiki.openstreetmap.org/wiki/Osmose
[overcat]: https://commons.wikimedia.org/wiki/COM:OVERCAT
[diffuse]: https://en.wikipedia.org/wiki/WP:DIFFUSE
[curlie]: https://curlie.org/docs/en/guidelines/subcategories.html
[overlap]: https://en.wikipedia.org/wiki/WP:OVERLAPCAT
[synonyms]: https://stackoverflow.blog/2010/08/tag-folksonomy-and-tag-synonyms
[ao3]: https://archiveofourown.org/wrangling_guidelines/2
[iabot]: https://meta.wikimedia.org/wiki/InternetArchiveBot
[linkrot]: https://en.wikipedia.org/wiki/Wikipedia:Link_rot
[maproulette]: https://wiki.openstreetmap.org/wiki/MapRoulette
[catalot]: https://commons.wikimedia.org/wiki/Help:Gadget-Cat-a-lot
[structured]: https://www.mediawiki.org/wiki/Growth/Structured_tasks
[filters]: https://en.wikipedia.org/wiki/Wikipedia:Edit_filter
