-- Objects can now be deleted for good. Queries mention tags by id, so another object must
-- never get the id of a deleted one: that's what AUTOINCREMENT is for.
--
-- It can't be added to a table, so this one is made again. The tables that refer to it are
-- dropped before, or their rows would be deleted with it.
CREATE TABLE old_object AS SELECT * FROM object;
CREATE TABLE old_reader AS SELECT * FROM reader;
CREATE TABLE old_tagging AS SELECT * FROM tagging;
DROP TABLE tagging;
DROP TABLE reader;
DROP TABLE object;

-- Bookmarks, tags and queries. Some columns depend on the kind.
CREATE TABLE object (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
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

-- To find the tags of an object that is deleted for good.
CREATE INDEX tagging_target ON tagging (target);

INSERT INTO object SELECT * FROM old_object;
INSERT INTO reader SELECT * FROM old_reader;
INSERT INTO tagging SELECT * FROM old_tagging;
DROP TABLE old_object;
DROP TABLE old_reader;
DROP TABLE old_tagging;
