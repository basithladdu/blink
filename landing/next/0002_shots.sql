CREATE TABLE shots (
  id TEXT PRIMARY KEY,
  made TEXT NOT NULL DEFAULT (datetime('now')),
  until TEXT NOT NULL,
  size INTEGER NOT NULL,
  kind TEXT NOT NULL,
  key TEXT NOT NULL,
  hidden INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX shots_until ON shots (until);
CREATE INDEX shots_made ON shots (made);
