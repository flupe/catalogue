-- To find the bookmarks with the same address quickly.
CREATE INDEX object_url ON object (url) WHERE url IS NOT NULL;
