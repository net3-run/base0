CREATE TABLE wide (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL,
  score i128 NOT NULL,
  tag u128 NOT NULL,
  code TEXT NOT NULL
);
CREATE UNIQUE INDEX wide_code ON wide (code);
CREATE INDEX wide_by_score ON wide (grp, score, id) INCLUDE (tag);
