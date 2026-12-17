CREATE FUNCTION cm_ev_ins(
  p_id u64,
  p_org u32,
  p_cat TEXT,
  p_sub TEXT,
  p_flag u8,
  p_active BOOLEAN,
  p_score BIGINT,
  p_tiny u8,
  p_big_u u128,
  p_big_s i128,
  p_code TEXT,
  p_tag TEXT
)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO cm_ev (id, org, cat, sub, flag, active, score, tiny, big_u, big_s, code, tag)
  VALUES (p_id, p_org, p_cat, p_sub, p_flag, p_active, p_score, p_tiny, p_big_u, p_big_s, p_code, p_tag)
  ON CONFLICT (id) DO NOTHING
  RETURNING id;
$$;

CREATE FUNCTION cm_ev_upsert(
  p_id u64,
  p_org u32,
  p_cat TEXT,
  p_sub TEXT,
  p_flag u8,
  p_active BOOLEAN,
  p_score BIGINT,
  p_tiny u8,
  p_big_u u128,
  p_big_s i128,
  p_code TEXT,
  p_tag TEXT
)
RETURNS VOID
LANGUAGE sql
AS $$
  INSERT INTO cm_ev (id, org, cat, sub, flag, active, score, tiny, big_u, big_s, code, tag)
  VALUES (p_id, p_org, p_cat, p_sub, p_flag, p_active, p_score, p_tiny, p_big_u, p_big_s, p_code, p_tag)
  ON CONFLICT (id) DO UPDATE SET
    org = EXCLUDED.org,
    cat = EXCLUDED.cat,
    sub = EXCLUDED.sub,
    flag = EXCLUDED.flag,
    active = EXCLUDED.active,
    score = EXCLUDED.score,
    tiny = EXCLUDED.tiny,
    big_u = EXCLUDED.big_u,
    big_s = EXCLUDED.big_s,
    code = EXCLUDED.code,
    tag = EXCLUDED.tag;
$$;

CREATE FUNCTION cm_ev_upd_org(p_org u32, p_active BOOLEAN, p_tag TEXT, p_score BIGINT)
RETURNS VOID
LANGUAGE sql
AS $$
  UPDATE cm_ev SET active = p_active, tag = p_tag, score = p_score WHERE org = p_org;
$$;

CREATE FUNCTION cm_ev_ins_sparse(
  p_id u64,
  p_org u32,
  p_cat TEXT,
  p_flag u8,
  p_active BOOLEAN,
  p_score BIGINT,
  p_tiny u8,
  p_big_u u128,
  p_big_s i128
)
RETURNS VOID
LANGUAGE sql
AS $$
  INSERT INTO cm_ev (id, org, cat, flag, active, score, tiny, big_u, big_s)
  VALUES (p_id, p_org, p_cat, p_flag, p_active, p_score, p_tiny, p_big_u, p_big_s);
$$;

CREATE FUNCTION cm_ev_upd_clear_tag(p_org u32)
RETURNS VOID
LANGUAGE sql
AS $$
  UPDATE cm_ev SET tag = NULL, code = NULL, sub = NULL WHERE org = p_org;
$$;

CREATE FUNCTION cm_ev_del_id(p_id u64)
RETURNS VOID
LANGUAGE sql
AS $$
  DELETE FROM cm_ev WHERE id = p_id;
$$;

CREATE FUNCTION cm_ev_del_org(p_org u32)
RETURNS VOID
LANGUAGE sql
AS $$
  DELETE FROM cm_ev WHERE org = p_org;
$$;

CREATE FUNCTION cm_cnt_total()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev;
$$;

CREATE FUNCTION cm_cnt_total_u64()
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT count(*)::u64 FROM cm_ev;
$$;

CREATE FUNCTION cm_cnt_null_col()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(tag) FROM cm_ev;
$$;

CREATE FUNCTION cm_cnt_null_lit()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(NULL) FROM cm_ev;
$$;

CREATE FUNCTION cm_cnt_contradiction()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE active AND NOT active;
$$;

CREATE FUNCTION cm_cnt_active()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE active;
$$;

CREATE FUNCTION cm_cnt_inactive()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE NOT active;
$$;

CREATE FUNCTION cm_cnt_flag(p_flag u8)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE flag = p_flag;
$$;

CREATE FUNCTION cm_cnt_org_cat(p_org u32, p_cat TEXT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE org = p_org AND cat = p_cat;
$$;

CREATE FUNCTION cm_cnt_in_cat(p_org u32, p_c1 TEXT, p_c2 TEXT, p_c3 TEXT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE org = p_org AND cat IN (p_c1, p_c2, p_c3);
$$;

CREATE FUNCTION cm_cnt_or_eq_same(p_c1 TEXT, p_c2 TEXT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE cat = p_c1 OR cat = p_c2;
$$;

CREATE FUNCTION cm_cnt_or_disjoint(p_org u32, p_cat TEXT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE (active AND org = p_org) OR (NOT active AND cat = p_cat);
$$;

CREATE FUNCTION cm_cnt_or_overlap(p_org u32, p_cat TEXT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE org = p_org OR cat = p_cat;
$$;

CREATE FUNCTION cm_cnt_const_filter(p_gate u32, p_org u32)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE p_gate > 0 AND org = p_org;
$$;

CREATE FUNCTION cm_cnt_offset(p_off u32)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev OFFSET p_off;
$$;

CREATE FUNCTION cm_cnt_dist_tag(p_org u32)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(DISTINCT tag) FROM cm_ev WHERE org = p_org;
$$;

CREATE FUNCTION cm_cnt_dist_global_tag()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(DISTINCT tag) FROM cm_ev WHERE active;
$$;

CREATE FUNCTION cm_cnt_dist_id()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(DISTINCT id) FROM cm_ev;
$$;

CREATE FUNCTION cm_cnt_dist_code()
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(DISTINCT code) FROM cm_ev;
$$;

CREATE FUNCTION cm_cnt_range_score(p_org u32, p_lo BIGINT, p_hi BIGINT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE org = p_org AND score >= p_lo AND score < p_hi;
$$;

CREATE FUNCTION cm_cnt_range_score_inc(p_org u32, p_lo BIGINT, p_hi BIGINT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE org = p_org AND score >= p_lo AND score <= p_hi;
$$;

CREATE FUNCTION cm_cnt_range_tiny(p_lo u8, p_hi u8)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE tiny > p_lo AND tiny <= p_hi;
$$;

CREATE FUNCTION cm_cnt_range_u128(p_lo u128)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE big_u >= p_lo;
$$;

CREATE FUNCTION cm_cnt_range_i128(p_hi i128)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE big_s <= p_hi;
$$;

CREATE FUNCTION cm_cnt_range_cat_text(p_lo TEXT, p_hi TEXT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT count(*) FROM cm_ev WHERE cat >= p_lo AND cat < p_hi;
$$;

CREATE FUNCTION cm_grp_cat(p_org u32)
RETURNS TABLE(cat TEXT, n BIGINT)
LANGUAGE sql
STABLE
AS $$
  SELECT cat, count(*) AS n FROM cm_ev WHERE org = p_org GROUP BY cat ORDER BY n DESC, cat ASC LIMIT 10;
$$;

CREATE FUNCTION cm_grp_sub_nullable()
RETURNS TABLE(sub TEXT, n BIGINT, nn BIGINT, nd BIGINT, nz BIGINT)
LANGUAGE sql
STABLE
AS $$
  SELECT sub, count(*), count(tag), count(DISTINCT tag), count(NULL)
  FROM cm_ev
  GROUP BY sub
  ORDER BY sub ASC NULLS FIRST
  LIMIT 20;
$$;

CREATE FUNCTION cm_grp_prefix(p_org u32, p_off u32, p_lim u32)
RETURNS TABLE(sub TEXT, n BIGINT)
LANGUAGE sql
STABLE
AS $$
  SELECT sub, count(*) AS n
  FROM cm_ev
  WHERE org = p_org
  GROUP BY sub
  ORDER BY n DESC, sub DESC NULLS LAST
  LIMIT p_lim OFFSET p_off;
$$;

-- @bounded
CREATE FUNCTION cm_grp_bounded()
RETURNS TABLE(cat TEXT, n BIGINT)
LANGUAGE sql
STABLE
AS $$
  SELECT cat, count(*) FROM cm_ev GROUP BY cat ORDER BY cat ASC LIMIT 5;
$$;

-- @bounded
CREATE FUNCTION cm_grp_bounded_nolim()
RETURNS TABLE(cat TEXT, n BIGINT)
LANGUAGE sql
STABLE
AS $$
  SELECT cat, count(*) FROM cm_ev GROUP BY cat ORDER BY cat ASC;
$$;

CREATE FUNCTION cm_grp_exists(p_org u32)
RETURNS BOOLEAN
LANGUAGE sql
STABLE
AS $$
  SELECT EXISTS(SELECT cat, count(*) FROM cm_ev WHERE org = p_org GROUP BY cat);
$$;

CREATE FUNCTION cm_scalar_sub(p_id u64, p_org u32)
RETURNS TABLE(cat TEXT, org_n BIGINT)
LANGUAGE sql
STABLE
AS $$
  SELECT e.cat, (SELECT count(*) FROM cm_ev WHERE org = p_org) FROM cm_ev AS e WHERE e.id = p_id;
$$;
