-- Persons are written like in formulas: '~lucas', '@cinema', 'users', 'public'.
-- Dates are written '2026-12-25', so that they sort correctly.

-- Bookmarks, tags and queries. Some columns depend on the kind.
CREATE TABLE object (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('bookmark', 'tag', 'query')),
  title TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  owner TEXT NOT NULL,
  creator TEXT NOT NULL, -- name of a user, without '~'
  created TEXT NOT NULL,
  trashed TEXT, -- when it was deleted, or NULL
  url TEXT,
  key TEXT,
  formula TEXT, -- mentions tags and queries by id: 'under:12'
  open INTEGER, -- 1 if the results also belong to the tags of the query
  -- Increases with each change, to notice when two people edit the same object.
  version INTEGER NOT NULL DEFAULT 1,
  CHECK ((url IS NOT NULL) = (kind = 'bookmark')),
  CHECK ((key IS NOT NULL) = (kind IN ('tag', 'query'))),
  CHECK ((formula IS NOT NULL) = (kind = 'query')),
  CHECK ((open IS NOT NULL) = (kind = 'query'))
) STRICT;

-- Tags and queries share the same names.
CREATE UNIQUE INDEX object_name ON object (owner, key)
  WHERE key IS NOT NULL AND trashed IS NULL;

-- To find the open queries quickly.
CREATE INDEX object_open ON object (id) WHERE open;

-- To find the bookmarks with the same address quickly.
CREATE INDEX object_url ON object (url) WHERE url IS NOT NULL;

-- Who can read an object, in addition to its owner.
CREATE TABLE reader (
  object INTEGER NOT NULL REFERENCES object ON DELETE CASCADE,
  person TEXT NOT NULL,
  PRIMARY KEY (object, person)
) STRICT, WITHOUT ROWID;

-- Which tags are on an object.
CREATE TABLE tagging (
  tag INTEGER NOT NULL REFERENCES object ON DELETE CASCADE,
  target INTEGER NOT NULL REFERENCES object ON DELETE CASCADE,
  creator TEXT NOT NULL, -- without '~'
  created TEXT NOT NULL,
  PRIMARY KEY (tag, target)
) STRICT, WITHOUT ROWID;

CREATE INDEX tagging_target ON tagging (target);

-- The groups of each user, given by the auth system.
CREATE TABLE membership (
  user TEXT NOT NULL, -- without '~'
  person TEXT NOT NULL, -- the group, with '@'
  PRIMARY KEY (user, person)
) STRICT, WITHOUT ROWID;

-- Who has logged in, to update their groups from time to time. Without a row, their
-- sessions are over.
CREATE TABLE login (
  user TEXT PRIMARY KEY, -- without '~'
  refresh_token TEXT, -- to ask the provider again, if it gave one
  checked INTEGER NOT NULL -- when we last asked, in seconds since 1970
) STRICT, WITHOUT ROWID;
