CREATE TABLE wishes (
  id INTEGER PRIMARY KEY,
  made TEXT NOT NULL DEFAULT (datetime('now')),
  text TEXT NOT NULL,
  contact TEXT NOT NULL DEFAULT ''
);
CREATE INDEX wishes_made ON wishes (made);
