-- A made-up catalogue, to try the site without a database.

INSERT INTO membership VALUES ('lucas', '@cinema'), ('peio', '@cinema');

INSERT INTO object (id, kind, title, owner, creator, created, key) VALUES
  (1, 'tag', 'Computer science', 'public', 'lucas', '2026-01-01', 'compsci'),
  (2, 'tag', 'Databases', 'public', 'lucas', '2026-01-01', 'databases'),
  (3, 'tag', 'SQLite', 'public', 'peio', '2026-01-01', 'sqlite'),
  (4, 'tag', 'Movies', 'public', 'peio', '2026-01-01', 'movies'),
  (5, 'tag', 'Peio''s favourite movies', '~peio', 'peio', '2026-01-01', 'movies'),
  (6, 'tag', 'To watch together', '@cinema', 'lucas', '2026-01-01', 'to-watch'),
  (7, 'tag', 'Gift ideas', '~lucas', 'lucas', '2026-01-01', 'gifts'),
  (30, 'tag', 'public', 'public', 'lucas', '2026-01-01', 'home'),
  (31, 'tag', 'users', 'users', 'lucas', '2026-01-01', 'home'),
  (32, 'tag', '@cinema', '@cinema', 'lucas', '2026-01-01', 'home'),
  (33, 'tag', '~lucas', '~lucas', 'lucas', '2026-01-01', 'home'),
  (34, 'tag', '~peio', '~peio', 'peio', '2026-01-01', 'home'),
  (40, 'tag', 'Books', 'public', 'lucas', '2026-01-01', 'books'),
  (41, 'tag', 'Science fiction', 'public', 'peio', '2026-01-01', 'sci-fi'),
  (42, 'tag', 'Dystopias', 'public', 'peio', '2026-01-01', 'dystopias'),
  (43, 'tag', 'Movies of the 80s', 'public', 'peio', '2026-01-01', '80s-movies'),
  (44, 'tag', 'To read', '~lucas', 'lucas', '2026-01-01', 'to-read');

INSERT INTO object (id, kind, title, owner, creator, created, url) VALUES
  (10, 'bookmark', 'SQLite query planner', 'public', 'lucas', '2026-01-10',
    'https://www.sqlite.org/queryplanner.html'),
  (11, 'bookmark', 'PostgreSQL documentation', 'users', 'peio', '2026-03-04',
    'https://www.postgresql.org/docs/'),
  (12, 'bookmark', 'Alien', 'public', 'peio', '2026-05-01',
    'https://en.wikipedia.org/wiki/Alien_(film)'),
  (13, 'bookmark', 'Brazil', '~peio', 'peio', '2026-06-01',
    'https://en.wikipedia.org/wiki/Brazil_(1985_film)'),
  (14, 'bookmark', 'Casablanca', '@cinema', 'lucas', '2026-07-01',
    'https://en.wikipedia.org/wiki/Casablanca_(film)'),
  (15, 'bookmark', 'SQLite FTS5', 'public', 'peio', date('now', '-50 days'),
    'https://sqlite.org/fts5.html'),
  (16, 'bookmark', 'Gift idea for Peio', '~lucas', 'lucas', date('now', '-20 days'),
    'https://example.org/gift'),
  (17, 'bookmark', 'The OCaml manual', '~lucas', 'lucas', date('now', '-5 days'),
    'https://ocaml.org/manual/'),
  (18, 'bookmark', 'Alien, on IMDb', 'public', 'lucas', date('now', '-3 days'),
    'https://www.imdb.com/title/tt0078748/'),
  (19, 'bookmark', 'Alien (1979)', '~lucas', 'lucas', '2026-05-20',
    'https://en.wikipedia.org/wiki/Alien_(film)'),
  (50, 'bookmark', 'Blade Runner', 'public', 'peio', '2026-02-01',
    'https://en.wikipedia.org/wiki/Blade_Runner'),
  (51, 'bookmark', 'Back to the Future', 'public', 'peio', '2026-02-02',
    'https://en.wikipedia.org/wiki/Back_to_the_Future'),
  (52, 'bookmark', 'The Matrix', 'public', 'lucas', '2026-02-03',
    'https://en.wikipedia.org/wiki/The_Matrix'),
  (53, 'bookmark', 'Amélie', 'public', 'lucas', '2026-02-04',
    'https://en.wikipedia.org/wiki/Am%C3%A9lie'),
  (54, 'bookmark', 'Dune', 'public', 'lucas', '2026-02-05',
    'https://en.wikipedia.org/wiki/Dune_(novel)'),
  (55, 'bookmark', 'Neuromancer', 'public', 'peio', '2026-02-06',
    'https://en.wikipedia.org/wiki/Neuromancer'),
  (56, 'bookmark', 'Nineteen Eighty-Four', 'public', 'lucas', '2026-02-07',
    'https://en.wikipedia.org/wiki/Nineteen_Eighty-Four'),
  (57, 'bookmark', 'Brave New World', 'public', 'peio', '2026-02-08',
    'https://en.wikipedia.org/wiki/Brave_New_World'),
  (58, 'bookmark', 'Pride and Prejudice', 'public', 'peio', '2026-02-09',
    'https://en.wikipedia.org/wiki/Pride_and_Prejudice'),
  (59, 'bookmark', 'The Name of the Rose', 'public', 'lucas', '2026-02-10',
    'https://en.wikipedia.org/wiki/The_Name_of_the_Rose'),
  (60, 'bookmark', 'Internet Speculative Fiction Database', 'public', 'peio',
    '2026-02-11', 'https://www.isfdb.org/');

UPDATE object SET description = 'Found it while looking for why a join was *slow*. In short:

- `EXPLAIN QUERY PLAN` shows how a query runs
- **SCAN** reads a whole table, **SEARCH** uses an index'
  WHERE id = 10;

UPDATE object SET description = 'Watch the *director''s cut*, but after the original.'
  WHERE id = 19;

INSERT INTO object (id, kind, title, owner, creator, created, key, formula, open) VALUES
  (20, 'query', 'Recent bookmarks', 'public', 'lucas', '2026-01-02', 'recent',
    'kind:bookmark and after:3m', 0),
  (21, 'query', 'Recent movies', 'public', 'lucas', '2026-01-02', 'recent-movies',
    'kind:bookmark and under:4 and after:3m', 0),
  (22, 'query', 'Everything from IMDb', 'public', 'peio', '2026-01-02', 'imdb',
    'url:imdb.com', 1),
  (23, 'query', 'Everything from sqlite.org', 'public', 'peio', '2026-01-02',
    'sqlite-site', 'url:sqlite.org', 1),
  (24, 'query', 'Bookmarks in no shared category', '~lucas', 'lucas', '2026-01-02',
    'unsorted', 'kind:bookmark and not under:(kind:tag and owned-by:public)', 0),
  (25, 'query', 'From my private tag', '~lucas', 'lucas', '2026-01-02', 'presents',
    'under:7', 0),
  (26, 'query', 'Everything that isn''t here', 'public', 'lucas', '2026-01-02',
    'paradox', 'not under:26', 0),
  -- The home of public contains all the categories, so it doesn't count as one.
  (27, 'query', 'Movies in no other category', 'public', 'lucas', '2026-01-02',
    'only-movies', 'kind:bookmark and under:4 and not under:(kind:tag and '
    || 'owned-by:public and not (is:4 or is:30))', 0);

INSERT INTO reader (object, person) VALUES
  (5, 'public'), (13, 'public'), (17, 'public'), (19, 'public'), (24, 'public'),
  (25, 'public'), (34, 'public');

INSERT INTO tagging (tag, target, creator, created) VALUES
  (1, 2, 'lucas', '2026-01-02'), (2, 3, 'lucas', '2026-01-02'),
  (2, 11, 'lucas', '2026-03-04'), (3, 23, 'peio', '2026-01-02'),
  (4, 12, 'peio', '2026-05-01'), (4, 5, 'peio', '2026-01-02'),
  (4, 21, 'lucas', '2026-01-02'), (4, 22, 'peio', '2026-01-02'),
  (4, 27, 'lucas', '2026-01-02'),
  (5, 13, 'peio', '2026-06-01'), (6, 14, 'lucas', '2026-07-01'),
  (6, 19, 'lucas', '2026-05-20'),
  (7, 16, 'lucas', '2026-01-02'), (7, 17, 'lucas', '2026-01-02'),
  (30, 1, 'lucas', '2026-01-02'), (30, 4, 'lucas', '2026-01-02'),
  (30, 20, 'lucas', '2026-01-02'), (32, 6, 'lucas', '2026-01-02'),
  (33, 7, 'lucas', '2026-01-02'), (33, 24, 'lucas', '2026-01-02'),
  (34, 5, 'peio', '2026-01-02');

-- Science fiction crosses books and movies, to narrow each one with the other.
INSERT INTO tagging (tag, target, creator, created) VALUES
  (30, 40, 'lucas', '2026-01-02'), (30, 41, 'peio', '2026-01-02'),
  (41, 42, 'peio', '2026-01-02'), (4, 43, 'peio', '2026-01-02'),
  (33, 44, 'lucas', '2026-01-02'),
  -- movies
  (4, 52, 'lucas', '2026-02-03'), (4, 53, 'lucas', '2026-02-04'),
  (43, 13, 'peio', '2026-06-01'), (43, 50, 'peio', '2026-02-01'),
  (43, 51, 'peio', '2026-02-02'),
  -- books
  (40, 54, 'lucas', '2026-02-05'), (40, 55, 'peio', '2026-02-06'),
  (40, 56, 'lucas', '2026-02-07'), (40, 57, 'peio', '2026-02-08'),
  (40, 58, 'peio', '2026-02-09'), (40, 59, 'lucas', '2026-02-10'),
  -- science fiction
  (41, 12, 'peio', '2026-05-01'), (41, 18, 'lucas', '2026-05-01'),
  (41, 51, 'peio', '2026-02-02'), (41, 52, 'lucas', '2026-02-03'),
  (41, 54, 'lucas', '2026-02-05'), (41, 55, 'peio', '2026-02-06'),
  (41, 60, 'peio', '2026-02-11'),
  (42, 13, 'peio', '2026-06-01'), (42, 50, 'peio', '2026-02-01'),
  (42, 56, 'lucas', '2026-02-07'), (42, 57, 'peio', '2026-02-08'),
  -- to read
  (44, 54, 'lucas', '2026-02-05'), (44, 55, 'lucas', '2026-02-06'),
  (44, 59, 'lucas', '2026-02-10');
