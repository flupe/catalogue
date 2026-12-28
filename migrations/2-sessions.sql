-- Who is logged in, by browser. Browsers keep the id in a cookie.
CREATE TABLE session (
  id TEXT PRIMARY KEY,
  expires INTEGER NOT NULL, -- in seconds since 1970
  record TEXT NOT NULL -- in JSON, only meaningful for the library tower-sessions
) STRICT, WITHOUT ROWID;
