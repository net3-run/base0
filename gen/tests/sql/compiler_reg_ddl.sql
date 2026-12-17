CREATE TABLE reg_item (
  id u64 NOT NULL PRIMARY KEY,
  role u8 NOT NULL DEFAULT 7::u8,
  opt_tag u32,
  code TEXT NOT NULL,
  ts u64 NOT NULL DEFAULT 0::u64
);
CREATE UNIQUE INDEX reg_item_code_uidx ON reg_item (code);
CREATE INDEX reg_item_ts_idx ON reg_item (ts ASC, id ASC);
CREATE INDEX reg_item_code_id_role_idx ON reg_item (code ASC, id ASC, role ASC);

CREATE TABLE reg_child (
  id u64 NOT NULL PRIMARY KEY,
  item_id u64 NOT NULL,
  a u32 NOT NULL,
  b TEXT NOT NULL
);
CREATE INDEX reg_child_item_idx ON reg_child (item_id ASC, id ASC);

CREATE TABLE reg_other (
  id u64 NOT NULL PRIMARY KEY,
  bid u64 NOT NULL
);
CREATE INDEX reg_other_bid_idx ON reg_other (bid ASC);

CREATE TABLE reg_adv (
  id u64 NOT NULL PRIMARY KEY,
  score BIGINT NOT NULL,
  opt_u32 u32,
  opt_code TEXT,
  note TEXT NOT NULL,
  tail_u32 u32
);
CREATE UNIQUE INDEX reg_adv_opt_code_uidx ON reg_adv (opt_code);
CREATE INDEX reg_adv_score_idx ON reg_adv (score ASC, id ASC);
CREATE INDEX reg_adv_opt_u32_asc_idx ON reg_adv (opt_u32 ASC, id ASC);
CREATE INDEX reg_adv_opt_u32_nf_idx ON reg_adv (opt_u32 ASC NULLS FIRST, id ASC);
CREATE INDEX reg_adv_opt_u32_desc_idx ON reg_adv (opt_u32 DESC, id ASC);
CREATE INDEX reg_adv_note_idx ON reg_adv (note, opt_u32 DESC, id);
CREATE INDEX reg_adv_partial_idx ON reg_adv (score, id) WHERE opt_u32 IS NOT NULL;
CREATE UNIQUE INDEX reg_adv_tail_uidx ON reg_adv (tail_u32);

CREATE TABLE reg_uniq_only (
  id u64 NOT NULL PRIMARY KEY,
  k u32 DEFAULT 0 NOT NULL,
  opt_signed BIGINT,
  tag TEXT DEFAULT 'x' NOT NULL,
  sub TEXT DEFAULT 'y' NOT NULL
);
CREATE UNIQUE INDEX reg_uniq_only_k_uidx ON reg_uniq_only (k);

CREATE TABLE reg_pu (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL,
  flag u8 NOT NULL,
  code TEXT NOT NULL,
  extra TEXT NOT NULL DEFAULT ''
);
CREATE INDEX reg_pu_grp_idx ON reg_pu (grp ASC, id ASC);
CREATE UNIQUE INDEX reg_pu_active_code_uidx ON reg_pu (code) WHERE flag > 0;

CREATE TABLE reg_cov_inc (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL,
  s BIGINT NOT NULL
);
CREATE INDEX reg_cov_inc_scan_idx ON reg_cov_inc (grp ASC, s DESC, id ASC);
CREATE INDEX reg_cov_inc_peer_idx ON reg_cov_inc (grp ASC, id ASC) INCLUDE (s);

CREATE TABLE reg_box (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL,
  flag BOOL NOT NULL,
  opt_flag BOOL,
  tag TEXT,
  signed_v BIGINT NOT NULL,
  ip INET NOT NULL
);
CREATE INDEX reg_box_grp_idx ON reg_box (grp ASC, id ASC);

CREATE TABLE reg_box_opt_ip (
  id u64 NOT NULL PRIMARY KEY,
  ip INET
);

CREATE TABLE reg_part_del (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL,
  flag u8 NOT NULL,
  tag TEXT
);
CREATE INDEX reg_part_del_grp_idx ON reg_part_del (grp ASC, id ASC);
CREATE INDEX reg_part_del_f0_idx ON reg_part_del (grp ASC, id ASC) WHERE flag = 0;
CREATE INDEX reg_part_del_fpos_idx ON reg_part_del (grp ASC, id ASC) WHERE flag > 0;
