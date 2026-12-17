CREATE FUNCTION reg_item_ins_default(p_id u64, p_code TEXT)
RETURNS TABLE(id u64, role u8, opt_tag u32)
LANGUAGE sql
AS $$
  INSERT INTO reg_item (id, code)
  VALUES (p_id, p_code)
  RETURNING id, role, opt_tag;
$$;

CREATE FUNCTION reg_item_get(p_id u64)
RETURNS TABLE(id u64, role u8, opt_tag u32)
LANGUAGE sql
STABLE
AS $$
  SELECT r.id, r.role, r.opt_tag FROM reg_item AS r WHERE r.id = p_id;
$$;

CREATE FUNCTION reg_item_get_opt_tag(p_id u64)
RETURNS u32
LANGUAGE sql
STABLE
AS $$
  SELECT r.opt_tag FROM reg_item AS r WHERE r.id = p_id;
$$;

CREATE FUNCTION reg_item_upd_code(p_id u64, p_code TEXT, p_ts u64)
RETURNS BOOL
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE reg_item
    SET role = 9, code = p_code, ts = p_ts
    WHERE id = p_id
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

CREATE FUNCTION reg_item_get_by_code(p_code TEXT)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT r.id FROM reg_item AS r WHERE r.code = p_code;
$$;

CREATE FUNCTION reg_item_get_role(p_id u64)
RETURNS u8
LANGUAGE sql
STABLE
AS $$
  SELECT r.role FROM reg_item AS r WHERE r.id = p_id;
$$;

CREATE FUNCTION reg_item_del_cte_lim(p_min_ts u64, p_lim BIGINT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT q.id
    FROM reg_item AS q
    WHERE q.ts >= p_min_ts AND q.role > 0::u8
    ORDER BY q.ts ASC, q.id ASC
    LIMIT p_lim
  ),
  r AS (
    DELETE FROM reg_item AS t
    USING batch AS b
    WHERE t.id = b.id
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

CREATE FUNCTION reg_exists_single_cte(p_a u32)
RETURNS BOOL
LANGUAGE sql
STABLE
AS $$
  WITH s AS (
    SELECT p_a AS a_val
  )
  SELECT EXISTS(SELECT 1 FROM s);
$$;

CREATE FUNCTION reg_nil_cte_select_tbl(p_id u64, p_code TEXT)
RETURNS TABLE(id u64, tag u64)
LANGUAGE sql
AS $$
  WITH ins AS (
    INSERT INTO reg_item (id, code)
    VALUES (p_id, p_code)
    ON CONFLICT (code) DO NOTHING
    RETURNING id
  )
  SELECT x.id, x.id FROM ins AS x;
$$;

CREATE FUNCTION reg_batch_col_extra_del(p_min_ts u64, p_min_id u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT q.id AS bid
    FROM reg_item AS q
    WHERE q.ts >= p_min_ts
  ),
  r AS (
    DELETE FROM reg_item AS t
    USING batch AS b
    WHERE t.id = b.bid AND bid >= p_min_id
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

CREATE FUNCTION reg_nil_cte_coalesce(p_id u64, p_code TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH ins AS (
    INSERT INTO reg_item (id, code)
    VALUES (p_id, p_code)
    ON CONFLICT (code) DO NOTHING
    RETURNING id
  )
  SELECT COALESCE(ins.id, 0::u64) FROM ins;
$$;

CREATE FUNCTION reg_multi_cte_ins(p_cid u64, p_a u32, p_b TEXT)
RETURNS TABLE(id u64, a u32, b TEXT)
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('reg_child:' || p_cid::TEXT, 0)
  );
  WITH pair AS (
    SELECT p_a AS a_val, p_b AS b_val
  ),
  ins_item AS (
    INSERT INTO reg_item (id, code)
    VALUES (p_cid, p_b)
    ON CONFLICT (code) DO NOTHING
    RETURNING id
  ),
  ins_child AS (
    INSERT INTO reg_child (id, item_id, a, b)
    SELECT p_cid, ins_item.id, pair.a_val, pair.b_val
    FROM ins_item, pair
    RETURNING id
  )
  SELECT c.id, c.a, c.b FROM reg_child AS c WHERE c.id = p_cid;
$$;

CREATE FUNCTION reg_del_with_subquery_cte(p_code TEXT)
RETURNS BOOL
LANGUAGE sql
AS $$
  WITH target AS (
    SELECT p_code AS code_val
  )
  DELETE FROM reg_item WHERE id = (SELECT r.id FROM reg_item AS r WHERE r.code = target.code_val);
$$;

CREATE FUNCTION reg_cte_phys_exists(p_id u64)
RETURNS BOOL
LANGUAGE sql
STABLE
AS $$
  WITH c AS (SELECT 1 AS a)
  SELECT EXISTS(SELECT 1 FROM reg_item AS r WHERE r.id = p_id) FROM c;
$$;

CREATE FUNCTION reg_batch_del_unaliased(p_ts u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT q.id FROM reg_item AS q WHERE q.ts = p_ts
  ),
  r AS (
    DELETE FROM reg_item
    USING batch
    WHERE reg_item.id = batch.id
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

CREATE FUNCTION reg_multi_cte_unqual(p_a BIGINT, p_a2 BIGINT, p_b BIGINT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  WITH c1 AS (
    SELECT p_a AS a
  ),
  c2 AS (
    SELECT p_a2 AS a, p_b AS b
  )
  SELECT a FROM c2;
$$;

CREATE FUNCTION reg_join_unqual_second(p_cid u64)
RETURNS TEXT
LANGUAGE sql
STABLE
AS $$
  SELECT code
  FROM reg_child AS c
  JOIN reg_item AS r ON c.item_id = r.id
  WHERE c.id = p_cid;
$$;

CREATE FUNCTION reg_null_scalar_cte_exists(p_id u64)
RETURNS BOOL
LANGUAGE sql
STABLE
AS $$
  WITH s AS (
    SELECT (SELECT r.opt_tag FROM reg_item AS r WHERE r.id = p_id) AS tag
  )
  SELECT EXISTS(SELECT 1 FROM s);
$$;

CREATE FUNCTION reg_ins_null_ret_exists(p_id u64, p_code TEXT)
RETURNS BOOL
LANGUAGE sql
AS $$
  WITH r AS (
    INSERT INTO reg_item (id, code) VALUES (p_id, p_code) RETURNING opt_tag
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

-- @bounded
CREATE FUNCTION reg_var_prefix_tuple_cmp(p_code TEXT, p_id u64, p_role u8)
RETURNS TABLE(id u64, role u8)
LANGUAGE sql
STABLE
AS $$
  SELECT r.id, r.role
  FROM reg_item AS r
  WHERE r.code = p_code AND (r.id, r.role) <= (p_id, p_role)
  ORDER BY r.id ASC, r.role ASC;
$$;

CREATE FUNCTION reg_other_ins(p_id u64, p_bid u64)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO reg_other (id, bid) VALUES (p_id, p_bid) RETURNING id;
$$;

CREATE FUNCTION reg_batch_inner_same_col(p_min_ts u64, p_bid u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT q.id AS bid
    FROM reg_item AS q
    WHERE q.ts >= p_min_ts
  ),
  r AS (
    DELETE FROM reg_item AS t
    USING batch AS b
    WHERE t.id = b.bid AND EXISTS (SELECT 1 FROM reg_other AS o WHERE bid = p_bid)
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

CREATE FUNCTION reg_join_unqual_where(p_cid u64, p_code TEXT)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT r.id
  FROM reg_child AS c
  JOIN reg_item AS r ON c.item_id = r.id
  WHERE c.id = p_cid AND code = p_code;
$$;

CREATE FUNCTION reg_corr_subquery_unqual(p_cid u64)
RETURNS TEXT
LANGUAGE sql
STABLE
AS $$
  SELECT (SELECT r.code FROM reg_item AS r WHERE r.id = item_id)
  FROM reg_child AS c
  WHERE c.id = p_cid;
$$;

CREATE FUNCTION reg_fast_del_bool_guard(p_id u64, p_allow BOOL)
RETURNS u64
LANGUAGE sql
AS $$
  WITH r AS (
    DELETE FROM reg_item WHERE id = p_id AND p_allow RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

CREATE FUNCTION reg_cte_col_shadow_tbl(p_id u64, p_val u64)
RETURNS BOOL
LANGUAGE sql
STABLE
AS $$
  WITH c AS (
    SELECT p_val AS role
  )
  SELECT EXISTS(SELECT 1 FROM reg_item AS r WHERE r.id = p_id AND c.role = 300);
$$;

CREATE FUNCTION reg_ins_cte_multi_ret(p_id u64, p_code TEXT, p_ts u64)
RETURNS TABLE(id u64, code TEXT, ts u64)
LANGUAGE sql
AS $$
  WITH ins AS (
    INSERT INTO reg_item (id, code, ts)
    VALUES (p_id, p_code, p_ts)
    RETURNING id, code, ts
  )
  SELECT ins.id, ins.code, ins.ts FROM ins;
$$;

CREATE FUNCTION reg_join_subquery_second_tbl(p_cid u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT r.id
  FROM reg_child AS c
  JOIN reg_item AS r ON c.item_id = r.id
  WHERE c.id = p_cid AND EXISTS (SELECT 1 FROM reg_other AS o WHERE o.id = r.ts);
$$;

CREATE FUNCTION reg_batch_del_subquery_target(p_min_ts u64, p_other_id u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT q.id
    FROM reg_item AS q
    WHERE q.ts >= p_min_ts
  ),
  r AS (
    DELETE FROM reg_item AS t
    USING batch AS b
    WHERE t.id = b.id AND EXISTS (SELECT 1 FROM reg_other AS o WHERE o.id = p_other_id AND o.bid = t.ts)
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

CREATE FUNCTION reg_unqual_cte_shadow_type(p_id u64, p_val u64)
RETURNS BOOL
LANGUAGE sql
STABLE
AS $$
  WITH c AS (
    SELECT p_val AS role
  )
  SELECT (SELECT role = 300 FROM c)
  FROM reg_item AS r
  WHERE r.id = p_id;
$$;

CREATE FUNCTION reg_zfirst_outer_cte_col(p_ts u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  WITH c AS (
    SELECT p_ts AS outer_x
  )
  SELECT outer_x
  FROM reg_item AS r
  WHERE r.ts = c.outer_x
  ORDER BY r.id ASC
  LIMIT 1;
$$;

CREATE FUNCTION reg_exists_star(p_cid u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT c.id
  FROM reg_child AS c
  WHERE c.id = p_cid AND EXISTS (SELECT * FROM reg_other AS o WHERE o.id = c.item_id);
$$;

CREATE FUNCTION reg_pkget_scalar_subquery_col(p_bid u64)
RETURNS TEXT
LANGUAGE sql
STABLE
AS $$
  SELECT r.code
  FROM reg_item AS r
  WHERE r.id = (SELECT id FROM reg_other AS o WHERE o.bid = p_bid LIMIT 1);
$$;

CREATE FUNCTION reg_cte_direct_bool(p_val u64)
RETURNS BOOL
LANGUAGE sql
STABLE
AS $$
  WITH c AS (
    SELECT p_val AS a
  )
  SELECT c.a > 0::u64 FROM c;
$$;

CREATE FUNCTION reg_tbl_subquery_bool(p_id u64)
RETURNS BOOL
LANGUAGE sql
STABLE
AS $$
  SELECT (SELECT r.ts > 0::u64 FROM reg_item AS r WHERE r.id = p_id);
$$;

CREATE FUNCTION reg_adv_ins(p_id u64, p_score BIGINT, p_opt_u32 u32, p_opt_code TEXT, p_note TEXT, p_tail_u32 u32)
RETURNS TABLE(id u64, score BIGINT, opt_u32 u32, opt_code TEXT, note TEXT, tail_u32 u32)
LANGUAGE sql
AS $$
  INSERT INTO reg_adv (id, score, opt_u32, opt_code, note, tail_u32)
  VALUES (p_id, p_score, p_opt_u32, p_opt_code, p_note, p_tail_u32)
  RETURNING id, score, opt_u32, opt_code, note, tail_u32;
$$;

CREATE FUNCTION reg_adv_get(p_id u64)
RETURNS TABLE(id u64, score BIGINT, opt_u32 u32, opt_code TEXT, note TEXT, tail_u32 u32)
LANGUAGE sql
STABLE
AS $$
  SELECT id, score, opt_u32, opt_code, note, tail_u32
  FROM reg_adv
  WHERE id = p_id;
$$;

-- @bounded
CREATE FUNCTION reg_adv_score_range(p_min BIGINT, p_max BIGINT)
RETURNS TABLE(id u64, score BIGINT)
LANGUAGE sql
STABLE
AS $$
  SELECT id, score
  FROM reg_adv
  WHERE score >= p_min AND score <= p_max
  ORDER BY score ASC, id ASC;
$$;

CREATE FUNCTION reg_adv_score_max(p_min BIGINT)
RETURNS BIGINT
LANGUAGE sql
STABLE
AS $$
  SELECT max(score)
  FROM reg_adv
  WHERE score >= p_min;
$$;

-- @bounded
CREATE FUNCTION reg_adv_opt_asc()
RETURNS TABLE(id u64, opt_u32 u32)
LANGUAGE sql
STABLE
AS $$
  SELECT id, opt_u32
  FROM reg_adv
  ORDER BY opt_u32 ASC, id ASC;
$$;

-- @bounded
CREATE FUNCTION reg_adv_opt_desc()
RETURNS TABLE(id u64, opt_u32 u32)
LANGUAGE sql
STABLE
AS $$
  SELECT id, opt_u32
  FROM reg_adv
  ORDER BY opt_u32 DESC, id ASC;
$$;

-- @bounded
CREATE FUNCTION reg_adv_hmget_note(p_min BIGINT)
RETURNS TABLE(id u64, note TEXT)
LANGUAGE sql
STABLE
AS $$
  SELECT id, note
  FROM reg_adv
  WHERE score >= p_min
  ORDER BY score ASC, id ASC;
$$;

CREATE FUNCTION reg_u64_add(p_a u64, p_b u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT p_a + p_b;
$$;

CREATE FUNCTION reg_u64_sub(p_a u64, p_b u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT p_a - p_b;
$$;

-- @bounded
CREATE FUNCTION reg_adv_after(p_min u32)
RETURNS TABLE(id u64, opt_u32 u32)
LANGUAGE sql STABLE AS $$
  SELECT id, opt_u32 FROM reg_adv
  WHERE opt_u32 > p_min ORDER BY opt_u32 ASC, id ASC;
$$;

CREATE FUNCTION reg_adv_from_desc(p_min u32)
RETURNS TABLE(id u64, opt_u32 u32)
LANGUAGE sql STABLE AS $$
  SELECT id, opt_u32 FROM reg_adv
  WHERE opt_u32 >= p_min ORDER BY opt_u32 DESC, id ASC LIMIT 1;
$$;

-- @bounded
CREATE FUNCTION reg_adv_between(p_note TEXT, p_max u32)
RETURNS TABLE(id u64, opt_u32 u32)
LANGUAGE sql STABLE AS $$
  SELECT id, opt_u32 FROM reg_adv
  WHERE note = p_note AND p_max > opt_u32 AND opt_u32 >= 10
  ORDER BY opt_u32 DESC, id ASC;
$$;

CREATE FUNCTION reg_adv_note_max(p_note TEXT)
RETURNS u32 LANGUAGE sql STABLE AS $$
  SELECT max(opt_u32) FROM reg_adv WHERE note = p_note;
$$;

CREATE FUNCTION reg_adv_tail()
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv WHERE tail_u32 = 1;
$$;

CREATE FUNCTION reg_adv_del_partial(p_tag u32)
RETURNS BOOL LANGUAGE sql AS $$
  DELETE FROM reg_adv WHERE score = 0 AND opt_u32 = p_tag;
$$;

CREATE FUNCTION reg_adv_del_above(p_min u32)
RETURNS BOOL LANGUAGE sql AS $$
  DELETE FROM reg_adv WHERE opt_u32 > p_min;
$$;

CREATE FUNCTION reg_adv_join(p_min BIGINT, p_max BIGINT, p_lim BIGINT)
RETURNS TABLE(id u64, bid u64)
LANGUAGE sql STABLE AS $$
  SELECT a.id, o.bid FROM reg_adv AS a JOIN reg_other AS o ON o.id = a.id
  WHERE a.score >= p_min AND a.score < p_max
  ORDER BY a.score, a.id LIMIT p_lim;
$$;

CREATE FUNCTION reg_adv_filtered_max(p_min BIGINT)
RETURNS u32 LANGUAGE sql STABLE AS $$
  SELECT max(opt_u32) FROM reg_adv WHERE score >= p_min;
$$;

-- @bounded
CREATE FUNCTION reg_adv_tuple(p_score BIGINT, p_tag u32)
RETURNS TABLE(id u64, score BIGINT)
LANGUAGE sql STABLE AS $$
  SELECT id, score FROM reg_adv
  WHERE (score, opt_u32) > (p_score, p_tag)
  ORDER BY score, id;
$$;

-- @bounded
CREATE FUNCTION reg_adv_null_cursor()
RETURNS TABLE(id u64, score BIGINT)
LANGUAGE sql STABLE AS $$
  SELECT id, score FROM reg_adv
  WHERE (score, id) > (3, NULL)
  ORDER BY score, id;
$$;

CREATE FUNCTION reg_adv_exists(p_min BIGINT, p_tag u32)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT 1 FROM reg_adv WHERE score >= p_min AND tail_u32 > p_tag);
$$;

CREATE FUNCTION reg_adv_null_ins(p_id u64, p_score BIGINT, p_note TEXT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_adv (id, score, note) VALUES (p_id, p_score, p_note) RETURNING id;
$$;

CREATE FUNCTION reg_adv_compare(p_id u64, p_score BIGINT)
RETURNS TABLE(id u64, above BOOL, same_row BOOL, different BOOL)
LANGUAGE sql STABLE AS $$
  SELECT id, (score, opt_u32) > (p_score, 10),
         (opt_u32, score) = (10, p_score),
         (opt_u32, score) <> (10, p_score)
  FROM reg_adv WHERE id = p_id;
$$;

CREATE FUNCTION reg_adv_pk_join()
RETURNS TABLE(id u64, bid u64)
LANGUAGE sql STABLE AS $$
  SELECT a.id, o.bid FROM reg_adv AS a JOIN reg_other AS o ON o.id = a.id
  ORDER BY a.id DESC LIMIT 2;
$$;

CREATE FUNCTION reg_adv_logic(p_id u64, p_flag BOOL)
RETURNS TABLE(id u64, both BOOL, either BOOL)
LANGUAGE sql STABLE AS $$
  SELECT id, (opt_u32 > 0) AND p_flag, (opt_u32 > 0) OR p_flag
  FROM reg_adv WHERE id = p_id;
$$;

CREATE FUNCTION reg_adv_exists_limit(p_id u64, p_lim BIGINT)
RETURNS TABLE(id u64, empty_set BOOL, by_pk BOOL, by_range BOOL)
LANGUAGE sql STABLE AS $$
  SELECT id, EXISTS(SELECT 1 FROM reg_adv WHERE id = p_id LIMIT 0),
         EXISTS(SELECT 1 FROM reg_adv WHERE id = p_id LIMIT p_lim),
         EXISTS(SELECT 1 FROM reg_adv WHERE score >= 0 LIMIT p_lim)
  FROM reg_adv WHERE id = p_id;
$$;

CREATE FUNCTION reg_cast_filter(p_tag u64)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv WHERE score >= 0 AND tail_u32::u64 = p_tag;
$$;

CREATE FUNCTION reg_reverse_tuple(p_score BIGINT, p_id u64)
RETURNS TABLE(id u64, score BIGINT) LANGUAGE sql STABLE AS $$
  SELECT id, score FROM reg_adv WHERE (p_score, p_id) > (score, id)
  ORDER BY score DESC, id DESC LIMIT 2;
$$;

CREATE FUNCTION reg_reverse_suffix(p_bid u64)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_other WHERE bid = p_bid ORDER BY id DESC LIMIT 1;
$$;

CREATE FUNCTION reg_partial_range(p_tag u32)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv WHERE score >= 1 AND opt_u32 > p_tag ORDER BY score, id LIMIT 1;
$$;

CREATE FUNCTION reg_tuple_eq(p_id u64, p_bid u64)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_other WHERE (id, bid) = (p_id, p_bid);
$$;

CREATE FUNCTION reg_adv_strict_gt(p_a BIGINT, p_b BIGINT)
RETURNS BOOL LANGUAGE sql IMMUTABLE STRICT AS $$
  SELECT p_a > p_b;
$$;

CREATE FUNCTION reg_adv_nonstrict_gt(p_a BIGINT, p_b BIGINT)
RETURNS BOOL LANGUAGE sql IMMUTABLE AS $$
  SELECT coalesce(p_a > p_b, false);
$$;

CREATE FUNCTION reg_adv_3vl_in(p_id u64, p_x u32, p_y u32)
RETURNS TABLE(id u64, in_list BOOL, not_in_list BOOL, not_pos BOOL)
LANGUAGE sql STABLE AS $$
  SELECT id, opt_u32 IN (p_x, p_y), opt_u32 NOT IN (p_x, NULL::u32), NOT (score > 0)
  FROM reg_adv WHERE id = p_id;
$$;

CREATE FUNCTION reg_adv_nulls_first_asc(p_lim BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv ORDER BY opt_u32 ASC NULLS FIRST, id ASC LIMIT p_lim;
$$;

CREATE FUNCTION reg_adv_nulls_last_asc(p_lim BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv ORDER BY opt_u32 ASC NULLS LAST, id ASC LIMIT p_lim;
$$;

CREATE FUNCTION reg_adv_nulls_last_desc(p_lim BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv ORDER BY opt_u32 DESC NULLS LAST, id DESC LIMIT p_lim;
$$;

CREATE FUNCTION reg_adv_page_off(p_min BIGINT, p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv WHERE score >= p_min ORDER BY score ASC, id ASC LIMIT p_lim OFFSET p_off;
$$;

-- @bounded
CREATE FUNCTION reg_adv_off_only(p_min BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv WHERE score >= p_min ORDER BY score ASC, id ASC OFFSET p_off;
$$;

-- @bounded
CREATE FUNCTION reg_adv_distinct_score(p_min BIGINT)
RETURNS SETOF BIGINT LANGUAGE sql STABLE AS $$
  SELECT DISTINCT score FROM reg_adv WHERE score >= p_min ORDER BY score ASC;
$$;

CREATE FUNCTION reg_adv_sum_opt(p_min BIGINT)
RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT sum(opt_u32)::bigint FROM reg_adv WHERE score >= p_min;
$$;

CREATE FUNCTION reg_adv_total_u32()
RETURNS u32 LANGUAGE sql STABLE AS $$
  SELECT count(*)::u32 FROM reg_adv;
$$;

CREATE FUNCTION reg_adv_total_u64()
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT count(*)::u64 FROM reg_adv;
$$;

-- @bounded
CREATE FUNCTION reg_adv_or_union(p_score BIGINT, p_tail u32)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv WHERE score = p_score OR tail_u32 = p_tail ORDER BY id ASC;
$$;

CREATE FUNCTION reg_adv_adaptive(p_min BIGINT, p_tag u32, p_lim BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_adv WHERE score >= p_min AND tail_u32 > p_tag ORDER BY score ASC, id ASC LIMIT p_lim;
$$;

CREATE FUNCTION reg_item_upd_from_cte(p_min_ts u64, p_role u8)
RETURNS u64 LANGUAGE sql AS $$
  WITH tgt AS (SELECT p_min_ts AS min_ts),
  r AS (
    UPDATE reg_item AS r SET role = p_role FROM tgt AS t WHERE r.ts >= t.min_ts RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_item_del_using_scalar(p_role u8, p_ts u64)
RETURNS u64 LANGUAGE sql AS $$
  WITH bound AS (SELECT p_ts AS max_ts),
  r AS (
    DELETE FROM reg_item AS r USING bound AS b WHERE r.ts >= b.max_ts AND r.role = p_role RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_adv_distinct_score_page(p_min BIGINT, p_lim BIGINT, p_off BIGINT)
RETURNS SETOF BIGINT LANGUAGE sql STABLE AS $$
  SELECT DISTINCT score FROM reg_adv WHERE score >= p_min
  ORDER BY score DESC LIMIT p_lim OFFSET p_off;
$$;

CREATE FUNCTION reg_adv_count_off(p_off BIGINT)
RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(*) FROM reg_adv OFFSET p_off;
$$;

CREATE FUNCTION reg_uniq_only_ins(p_id u64, p_k u32, p_s BIGINT, p_tag TEXT, p_sub TEXT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_uniq_only (id, k, opt_signed, tag, sub)
  VALUES (p_id, p_k, p_s, p_tag, p_sub)
  RETURNING id;
$$;

CREATE FUNCTION reg_uniq_only_by_k(p_k u32)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_uniq_only WHERE k = p_k;
$$;

CREATE FUNCTION reg_uniq_only_del_ge(p_min u32)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (DELETE FROM reg_uniq_only WHERE k >= p_min RETURNING 1)
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_uniq_only_expr(p_id u64)
RETURNS TABLE(id u64, neg_is_null BOOL, neg_coal BIGINT, cast_bool BOOL)
LANGUAGE sql STABLE AS $$
  SELECT id, (-opt_signed) IS NULL, COALESCE(-opt_signed, 0::bigint), (k > 0)::bool
  FROM reg_uniq_only WHERE id = p_id;
$$;

-- @bounded
CREATE FUNCTION reg_uniq_only_distinct_nul(p_min u32)
RETURNS TABLE(tag TEXT, sub TEXT) LANGUAGE sql STABLE AS $$
  SELECT DISTINCT tag, sub FROM reg_uniq_only WHERE k >= p_min;
$$;

CREATE FUNCTION reg_pu_ins(p_id u64, p_grp u32, p_flag u8, p_code TEXT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_pu (id, grp, flag, code)
  VALUES (p_id, p_grp, p_flag, p_code)
  RETURNING id;
$$;

CREATE FUNCTION reg_pu_flip(p_grp u32)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (
    UPDATE reg_pu
    SET flag = 1::u8 - flag
    WHERE grp = p_grp
    RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_pu_clear(p_grp u32)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (
    UPDATE reg_pu
    SET flag = 0::u8
    WHERE grp = p_grp
    RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_pu_by_code(p_code TEXT)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_pu WHERE code = p_code AND flag > 0;
$$;

CREATE FUNCTION reg_child_ins(p_id u64, p_item_id u64, p_a u32, p_b TEXT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_child (id, item_id, a, b)
  VALUES (p_id, p_item_id, p_a, p_b)
  RETURNING id;
$$;

-- @bounded
CREATE FUNCTION reg_child_join_raw(p_item_id u64)
RETURNS TABLE(id u64, a u32, b TEXT, bid u64)
LANGUAGE sql STABLE AS $$
  SELECT c.id, c.a, c.b, o.bid
  FROM reg_child AS c
  JOIN reg_other AS o ON o.id = c.id
  WHERE c.item_id = p_item_id;
$$;

CREATE FUNCTION reg_cov_inc_ins(p_id u64, p_grp u32, p_s BIGINT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_cov_inc (id, grp, s) VALUES (p_id, p_grp, p_s) RETURNING id;
$$;

CREATE FUNCTION reg_cov_inc_set(p_grp u32, p_s BIGINT)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (UPDATE reg_cov_inc SET s = p_s WHERE grp = p_grp RETURNING 1)
  SELECT count(*)::u64 FROM r;
$$;

-- @bounded
CREATE FUNCTION reg_cov_inc_by_grp(p_grp u32)
RETURNS TABLE(id u64, s BIGINT) LANGUAGE sql STABLE AS $$
  SELECT id, s FROM reg_cov_inc WHERE grp = p_grp ORDER BY id ASC;
$$;

CREATE FUNCTION reg_box_ins(p_id u64, p_grp u32, p_flag BOOL, p_opt_flag BOOL, p_tag TEXT, p_signed BIGINT, p_ip INET)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_box (id, grp, flag, opt_flag, tag, signed_v, ip)
  VALUES (p_id, p_grp, p_flag, p_opt_flag, p_tag, p_signed, p_ip)
  RETURNING id;
$$;

CREATE FUNCTION reg_box_upd_join(p_id u64)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (
    UPDATE reg_box AS b
    SET tag = a.note
    FROM reg_other AS o
    JOIN reg_adv AS a ON a.id = o.id
    WHERE b.id = p_id AND o.id = b.id
    RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_box_del_join(p_id u64)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (
    DELETE FROM reg_box AS b
    USING reg_other AS o
    JOIN reg_adv AS a ON a.id = o.id
    WHERE b.id = p_id AND o.id = b.id
    RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_box_upsert_tbl(p_id u64, p_grp u32, p_signed BIGINT, p_ip INET)
RETURNS TABLE(id u64, grp u32, signed_v BIGINT) LANGUAGE sql AS $$
  INSERT INTO reg_box (id, grp, flag, opt_flag, tag, signed_v, ip)
  VALUES (p_id, p_grp, false, NULL, 'new', p_signed, p_ip)
  ON CONFLICT (id) DO UPDATE
  SET signed_v = signed_v + 1, grp = excluded.grp
  WHERE flag = true
  RETURNING id, grp, signed_v;
$$;

CREATE FUNCTION reg_box_1col_select(p_id u64, p_grp u32, p_ip INET)
RETURNS TABLE(id u64) LANGUAGE sql AS $$
  INSERT INTO reg_box (id, grp, flag, opt_flag, tag, signed_v, ip)
  VALUES (p_id, p_grp, true, NULL, NULL, 0, p_ip)
  ON CONFLICT (id) DO SELECT
  RETURNING id;
$$;

CREATE FUNCTION reg_box_1col_nothing(p_id u64, p_grp u32, p_ip INET)
RETURNS TABLE(id u64) LANGUAGE sql AS $$
  INSERT INTO reg_box (id, grp, flag, opt_flag, tag, signed_v, ip)
  VALUES (p_id, p_grp, true, NULL, NULL, 0, p_ip)
  ON CONFLICT (id) DO NOTHING
  RETURNING id;
$$;

CREATE FUNCTION reg_box_void_nothing(p_id u64, p_grp u32, p_ip INET)
RETURNS void LANGUAGE sql AS $$
  INSERT INTO reg_box (id, grp, flag, opt_flag, tag, signed_v, ip)
  VALUES (p_id, p_grp, true, NULL, NULL, 0, p_ip)
  ON CONFLICT (id) DO NOTHING;
$$;

-- @bounded
CREATE FUNCTION reg_box_setof_tag(p_grp u32)
RETURNS SETOF TEXT LANGUAGE sql STABLE AS $$
  SELECT tag FROM reg_box WHERE grp = p_grp ORDER BY id ASC;
$$;

-- @bounded
CREATE FUNCTION reg_box_setof_flag(p_grp u32)
RETURNS SETOF BOOL LANGUAGE sql STABLE AS $$
  SELECT opt_flag FROM reg_box WHERE grp = p_grp ORDER BY id ASC;
$$;

CREATE FUNCTION reg_box_opt_ip_ins(p_id u64, p_ip INET)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_box_opt_ip (id, ip) VALUES (p_id, p_ip) RETURNING id;
$$;

CREATE FUNCTION reg_box_opt_ip_get(p_id u64)
RETURNS INET LANGUAGE sql STABLE AS $$
  SELECT ip FROM reg_box_opt_ip WHERE id = p_id;
$$;

CREATE FUNCTION reg_box_cte_bool_filter(p_id u64, p_flag BOOL)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  WITH c AS (SELECT 1::u64 AS id, p_flag AS flag)
  SELECT r.id FROM reg_box AS r WHERE r.id = p_id AND c.flag;
$$;

CREATE FUNCTION reg_box_cte_bool_row(p_flag BOOL)
RETURNS TABLE(id u64, flag BOOL) LANGUAGE sql STABLE AS $$
  WITH c AS (SELECT 1::u64 AS id, p_flag AS flag)
  SELECT id, c.flag FROM c;
$$;

-- @bounded
CREATE FUNCTION reg_box_pkin_ord(p_a u64, p_b u64, p_c u64)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_box WHERE id IN (p_a, p_b, p_c) ORDER BY id DESC;
$$;

-- @bounded
CREATE FUNCTION reg_item_uniqin_ord(p_a TEXT, p_b TEXT)
RETURNS SETOF TEXT LANGUAGE sql STABLE AS $$
  SELECT code FROM reg_item WHERE code IN (p_a, p_b) ORDER BY code DESC;
$$;

CREATE FUNCTION reg_box_lower(p_s TEXT)
RETURNS TEXT LANGUAGE sql IMMUTABLE AS $$
  SELECT lower(p_s);
$$;

CREATE FUNCTION reg_box_lit_in(p_id u64)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  SELECT 1 IN (grp, 2) FROM reg_box WHERE id = p_id;
$$;

CREATE FUNCTION reg_box_opt_ip_in_empty(p_id u64)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  SELECT ip IN (''::inet, '10.0.0.1'::inet) FROM reg_box_opt_ip WHERE id = p_id;
$$;

CREATE FUNCTION reg_box_subquery_off_null(p_grp u32)
RETURNS TEXT LANGUAGE sql STABLE AS $$
  SELECT (SELECT tag FROM reg_box WHERE grp = p_grp ORDER BY signed_v ASC, id ASC OFFSET 1);
$$;

CREATE FUNCTION reg_box_row_bool_cmp(p_id u64)
RETURNS TABLE(lt_v BOOL, eq_v BOOL) LANGUAGE sql STABLE AS $$
  SELECT (flag, id) < (signed_v > 0, 999::u64), (flag, id) = (signed_v > 0, id)
  FROM reg_box WHERE id = p_id;
$$;

CREATE FUNCTION reg_box_sum_u64(p_grp u32)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT sum(signed_v)::u64 FROM reg_box WHERE grp = p_grp;
$$;

CREATE FUNCTION reg_box_upd_ip(p_id u64, p_ip INET)
RETURNS BOOL LANGUAGE sql AS $$
  WITH r AS (
    UPDATE reg_box SET ip = p_ip WHERE id = p_id RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

-- @bounded
CREATE FUNCTION reg_box_distinct_order_nonproj(p_grp u32)
RETURNS SETOF TEXT LANGUAGE sql STABLE AS $$
  SELECT DISTINCT tag FROM reg_box WHERE grp = p_grp ORDER BY signed_v DESC, id DESC;
$$;

-- @bounded
CREATE FUNCTION reg_box_distinct_1col_tbl(p_grp u32)
RETURNS TABLE(signed_v BIGINT) LANGUAGE sql STABLE AS $$
  SELECT DISTINCT signed_v FROM reg_box WHERE grp = p_grp ORDER BY signed_v ASC;
$$;

CREATE FUNCTION reg_box_agg_tbl(p_grp u32)
RETURNS TABLE(c u64) LANGUAGE sql STABLE AS $$
  SELECT count(*)::u64 FROM reg_box WHERE grp = p_grp;
$$;

CREATE FUNCTION reg_box_agg_setof(p_grp u32)
RETURNS SETOF BIGINT LANGUAGE sql STABLE AS $$
  SELECT sum(signed_v)::bigint FROM reg_box WHERE grp = p_grp;
$$;

CREATE FUNCTION reg_box_agg_tbl_empty()
RETURNS TABLE(s BIGINT) LANGUAGE sql STABLE AS $$
  SELECT sum(signed_v)::bigint FROM reg_box WHERE grp = 0::u32 AND 1 = 0;
$$;

CREATE FUNCTION reg_box_upd_exist_multi(p_id u64, p_b1 u64, p_b2 u64)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (
    UPDATE reg_box AS b
    SET signed_v = signed_v + 10
    FROM reg_other AS o
    WHERE b.id = p_id AND o.bid IN (p_b1, p_b2)
    RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_box_cte_bool_expr(p_id u64, p_v BIGINT)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  WITH c AS (
    SELECT p_v > 0 AS ok
  )
  SELECT EXISTS(SELECT 1 FROM reg_box AS b WHERE b.id = p_id AND b.flag = c.ok AND c.ok);
$$;

CREATE FUNCTION reg_adv_oc_nil_ret(p_id u64, p_code TEXT, p_note TEXT)
RETURNS TABLE(flag_ok BOOL, sub_x u64) LANGUAGE sql AS $$
  WITH ins AS (
    INSERT INTO reg_adv (id, score, opt_code, note)
    VALUES (p_id, 1::bigint, p_code, p_note)
    ON CONFLICT (opt_code) DO NOTHING
    RETURNING opt_u32 IS NOT NULL AS flag_ok, (SELECT id FROM reg_other WHERE id = p_id) AS sub_x
  )
  SELECT ins.flag_ok, ins.sub_x FROM ins;
$$;

CREATE FUNCTION reg_box_agg_empty_off(p_off BIGINT)
RETURNS TABLE(c u64) LANGUAGE sql STABLE AS $$
  SELECT count(*)::u64 FROM reg_box WHERE 1 = 0 OFFSET p_off;
$$;

CREATE FUNCTION reg_box_sub_agg_guard(p_flag BOOL, p_grp u32, p_off BIGINT, p_lim BIGINT)
RETURNS TABLE(c1 u64, c2 u64) LANGUAGE sql STABLE AS $$
  SELECT
    (SELECT count(*)::u64 FROM reg_box WHERE p_flag AND grp = p_grp OFFSET p_off),
    (SELECT count(*)::u64 FROM reg_box WHERE 1 = 0 LIMIT p_lim OFFSET p_off);
$$;

CREATE FUNCTION reg_box_exists_agg_off(p_off BIGINT)
RETURNS TABLE(e_const BOOL, e_off BOOL) LANGUAGE sql STABLE AS $$
  SELECT
    EXISTS(SELECT count(*) FROM reg_box WHERE 1 = 0),
    EXISTS(SELECT count(*) FROM reg_box WHERE 1 = 0 OFFSET p_off);
$$;

CREATE FUNCTION reg_box_idx_in_limit1(p_g1 u32, p_g2 u32, p_g3 u32)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_box WHERE grp IN (p_g1, p_g2, p_g3) LIMIT 1;
$$;

CREATE FUNCTION reg_box_sub_order_off1(p_grp u32)
RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT (SELECT signed_v FROM reg_box WHERE grp = p_grp ORDER BY signed_v ASC, id ASC LIMIT 1 OFFSET 1);
$$;

CREATE FUNCTION reg_box_cte_1col_tbl(p_flag BOOL)
RETURNS TABLE(flag BOOL) LANGUAGE sql STABLE AS $$
  WITH c AS (
    SELECT p_flag AS f
  )
  SELECT c.f FROM c;
$$;

-- @bounded
CREATE FUNCTION reg_box_order_bool_expr(p_grp u32)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM reg_box WHERE grp = p_grp ORDER BY (signed_v > 0) DESC, id ASC;
$$;

CREATE FUNCTION reg_adv_oc_count(p_id u64, p_code TEXT)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (
    INSERT INTO reg_adv (id, score, opt_code, note)
    VALUES (p_id, 1::bigint, p_code, 'oc')
    ON CONFLICT (opt_code) DO NOTHING
    RETURNING id
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_adv_oc_exists_from(p_id u64, p_code TEXT)
RETURNS TABLE(ok BOOL) LANGUAGE sql AS $$
  WITH r AS (
    INSERT INTO reg_adv (id, score, opt_code, note)
    VALUES (p_id, 1::bigint, p_code, 'ex')
    ON CONFLICT (opt_code) DO NOTHING
    RETURNING id
  )
  SELECT EXISTS(SELECT 1 FROM r) FROM r;
$$;

CREATE FUNCTION reg_part_del_ins(p_id u64, p_grp u32, p_flag u8)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO reg_part_del (id, grp, flag) VALUES (p_id, p_grp, p_flag) RETURNING id;
$$;

CREATE FUNCTION reg_part_del_lim_pkin(p_a u64, p_b u64)
RETURNS u64 LANGUAGE sql AS $$
  WITH batch AS (
    SELECT id FROM reg_part_del WHERE id IN (p_a, p_b) LIMIT 1
  ),
  d AS (
    DELETE FROM reg_part_del USING batch WHERE reg_part_del.id = batch.id RETURNING 1
  )
  SELECT count(*)::u64 FROM d;
$$;

CREATE FUNCTION reg_part_del_lim_idxin(p_g1 u32, p_g2 u32)
RETURNS u64 LANGUAGE sql AS $$
  WITH batch AS (
    SELECT id FROM reg_box WHERE grp IN (p_g1, p_g2) LIMIT 1
  ),
  d AS (
    DELETE FROM reg_box USING batch WHERE reg_box.id = batch.id RETURNING 1
  )
  SELECT count(*)::u64 FROM d;
$$;

CREATE FUNCTION reg_part_del_lim_union(p_a u64, p_b u64)
RETURNS u64 LANGUAGE sql AS $$
  WITH batch AS (
    SELECT id FROM reg_part_del WHERE id = p_a OR id = p_b LIMIT 1
  ),
  d AS (
    DELETE FROM reg_part_del USING batch WHERE reg_part_del.id = batch.id RETURNING 1
  )
  SELECT count(*)::u64 FROM d;
$$;

CREATE FUNCTION reg_part_del_lim_pu(p_grp u32)
RETURNS u64 LANGUAGE sql AS $$
  WITH batch AS (
    SELECT id FROM reg_part_del WHERE grp = p_grp LIMIT 1
  ),
  d AS (
    DELETE FROM reg_part_del USING batch WHERE reg_part_del.id = batch.id RETURNING 1
  )
  SELECT count(*)::u64 FROM d;
$$;

-- @bounded
CREATE FUNCTION reg_part_del_upd_from_setof(p_grp u32)
RETURNS SETOF u64 LANGUAGE sql AS $$
  WITH u AS (
    UPDATE reg_part_del SET tag = 'done' WHERE grp = p_grp RETURNING 1
  )
  SELECT 42::u64 FROM u;
$$;

CREATE FUNCTION reg_part_del_upd_from_sub(p_grp u32)
RETURNS u64 LANGUAGE sql AS $$
  WITH u AS (
    UPDATE reg_part_del SET tag = 'sub' WHERE grp = p_grp RETURNING 1
  )
  SELECT (SELECT 42::u64 FROM u);
$$;

CREATE FUNCTION reg_union_pk_exists(p_a u64, p_b u64)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT 1 FROM reg_part_del WHERE id = p_a OR id = p_b);
$$;

CREATE FUNCTION reg_union_pk_sub_lim1(p_a u64, p_b u64)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT (SELECT id FROM reg_part_del WHERE id = p_a OR id = p_b LIMIT 1);
$$;

CREATE FUNCTION reg_upd_union_tail(p_grp u32, p_a u64, p_b u64)
RETURNS u64 LANGUAGE sql AS $$
  WITH r AS (
    UPDATE reg_box AS b
    SET signed_v = signed_v + 1
    FROM reg_other AS o
    WHERE b.grp = p_grp AND o.id IN (p_a, p_b)
    RETURNING 1
  )
  SELECT count(*)::u64 FROM r;
$$;

CREATE FUNCTION reg_cte_count_inet(p_id u64, p_ip INET)
RETURNS TABLE(c_sel u64, c_ins u64) LANGUAGE sql AS $$
  WITH s AS (
    SELECT p_ip AS ip
  ),
  ins AS (
    INSERT INTO reg_box_opt_ip (id, ip) VALUES (p_id, p_ip)
    ON CONFLICT (id) DO NOTHING
    RETURNING ip
  )
  SELECT
    (SELECT count(s.ip)::u64 FROM s),
    (SELECT count(ins.ip)::u64 FROM ins);
$$;

-- @bounded
CREATE FUNCTION reg_item_union_nonpk(p_id u64, p_code TEXT)
RETURNS TABLE(role u8) LANGUAGE sql STABLE AS $$
  SELECT role FROM reg_item WHERE id = p_id OR code = p_code;
$$;

CREATE FUNCTION reg_guarded_write(p_id u64, p_gate u64)
RETURNS bool LANGUAGE sql AS $$
  WITH allowed AS (
    SELECT p_id AS id WHERE p_gate > 0::u64
  ), written AS (
    INSERT INTO reg_other (id, bid) SELECT allowed.id, p_gate FROM allowed
    ON CONFLICT (id) DO NOTHING RETURNING id
  )
  SELECT EXISTS(SELECT 1 FROM written);
$$;
