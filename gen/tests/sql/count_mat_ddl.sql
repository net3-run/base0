CREATE TABLE cm_ev (
  id u64 NOT NULL PRIMARY KEY,
  org u32 NOT NULL,
  cat TEXT NOT NULL,
  sub TEXT,
  flag u8 NOT NULL,
  active BOOLEAN NOT NULL,
  score BIGINT NOT NULL,
  tiny u8 NOT NULL,
  big_u u128 NOT NULL,
  big_s i128 NOT NULL,
  code TEXT,
  tag TEXT
);

CREATE UNIQUE INDEX cm_ev_uq_code ON cm_ev (code);
CREATE INDEX cm_ev_org_score ON cm_ev (org, score);
CREATE INDEX cm_ev_flag_only ON cm_ev (flag);
