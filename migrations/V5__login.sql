-- Who has logged in, to update their groups from time to time. Without a row, their
-- sessions are over.
CREATE TABLE login (
  user TEXT PRIMARY KEY, -- without '~'
  refresh_token TEXT, -- to ask the provider again, if it gave one
  checked INTEGER NOT NULL -- when we last asked, in seconds since 1970
) STRICT, WITHOUT ROWID;
