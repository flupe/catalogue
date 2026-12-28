-- A made-up catalogue, to try the site without a database.

INSERT INTO membership VALUES ('lucas', 'g:cinema'), ('peio', 'g:cinema');

INSERT INTO object (id, kind, title, owner, creator, created, key) VALUES
  (1, 'tag', 'Computer science', 'g:public', 'lucas', '2026-01-01', 'compsci'),
  (2, 'tag', 'Databases', 'g:public', 'lucas', '2026-01-01', 'databases'),
  (3, 'tag', 'SQLite', 'g:public', 'peio', '2026-01-01', 'sqlite'),
  (4, 'tag', 'Movies', 'g:public', 'peio', '2026-01-01', 'movies'),
  (5, 'tag', 'Peio''s favourite movies', 'u:peio', 'peio', '2026-01-01', 'movies'),
  (6, 'tag', 'To watch together', 'g:cinema', 'lucas', '2026-01-01', 'to-watch'),
  (7, 'tag', 'Gift ideas', 'u:lucas', 'lucas', '2026-01-01', 'gifts');

INSERT INTO object (id, kind, title, owner, creator, created, url) VALUES
  (10, 'bookmark', 'SQLite query planner', 'g:public', 'lucas', '2026-01-10',
    'https://www.sqlite.org/queryplanner.html'),
  (11, 'bookmark', 'PostgreSQL documentation', 'g:signed-users', 'peio', '2026-03-04',
    'https://www.postgresql.org/docs/'),
  (12, 'bookmark', 'Alien', 'g:public', 'peio', '2026-05-01',
    'https://en.wikipedia.org/wiki/Alien_(film)'),
  (13, 'bookmark', 'Brazil', 'u:peio', 'peio', '2026-06-01',
    'https://en.wikipedia.org/wiki/Brazil_(1985_film)'),
  (14, 'bookmark', 'Casablanca', 'g:cinema', 'lucas', '2026-07-01',
    'https://en.wikipedia.org/wiki/Casablanca_(film)'),
  (15, 'bookmark', 'SQLite FTS5', 'g:public', 'peio', date('now', '-50 days'),
    'https://sqlite.org/fts5.html'),
  (16, 'bookmark', 'Gift idea for Peio', 'u:lucas', 'lucas', date('now', '-20 days'),
    'https://example.org/gift'),
  (17, 'bookmark', 'The OCaml manual', 'u:lucas', 'lucas', date('now', '-5 days'),
    'https://ocaml.org/manual/'),
  (18, 'bookmark', 'Alien, on IMDb', 'g:public', 'lucas', date('now', '-3 days'),
    'https://www.imdb.com/title/tt0078748/');

UPDATE object SET description = 'Found it while looking for why a join was slow.'
  WHERE id = 10;

INSERT INTO object (id, kind, title, owner, creator, created, key, formula, open) VALUES
  (20, 'query', 'Recent bookmarks', 'g:public', 'lucas', '2026-01-02', 'recent',
    'kind:bookmark and after:3m', 0),
  (21, 'query', 'Recent movies', 'g:public', 'lucas', '2026-01-02', 'recent-movies',
    'kind:bookmark and under:4 and after:3m', 0),
  (22, 'query', 'Everything from IMDb', 'g:public', 'peio', '2026-01-02', 'imdb',
    'url:imdb.com', 1),
  (23, 'query', 'Everything from sqlite.org', 'g:public', 'peio', '2026-01-02',
    'sqlite-site', 'url:sqlite.org', 1),
  (24, 'query', 'Bookmarks in no shared category', 'u:lucas', 'lucas', '2026-01-02',
    'unsorted', 'kind:bookmark and not (under:1 or under:4)', 0),
  (25, 'query', 'From my private tag', 'u:lucas', 'lucas', '2026-01-02', 'presents',
    'under:7', 0),
  (26, 'query', 'Everything that isn''t here', 'g:public', 'lucas', '2026-01-02',
    'paradox', 'not under:26', 0);

INSERT INTO reader (object, person) VALUES
  (5, 'g:public'), (13, 'g:public'), (17, 'g:public'), (24, 'g:public'),
  (25, 'g:public');

INSERT INTO tagging (tag, target, creator, created) VALUES
  (1, 2, 'lucas', '2026-01-02'), (2, 3, 'lucas', '2026-01-02'),
  (2, 11, 'lucas', '2026-03-04'), (3, 23, 'peio', '2026-01-02'),
  (4, 12, 'peio', '2026-05-01'), (4, 5, 'peio', '2026-01-02'),
  (4, 21, 'lucas', '2026-01-02'), (4, 22, 'peio', '2026-01-02'),
  (5, 13, 'peio', '2026-06-01'), (6, 14, 'lucas', '2026-07-01'),
  (7, 16, 'lucas', '2026-01-02'), (7, 17, 'lucas', '2026-01-02');
