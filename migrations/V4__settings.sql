-- What each user has chosen on the page of settings. Without a row, or with NULL, it's
-- what everyone has at first.
CREATE TABLE setting (
  user TEXT PRIMARY KEY, -- without '~'
  sidebar INTEGER REFERENCES object ON DELETE SET NULL -- the tag that it shows
) STRICT, WITHOUT ROWID;
