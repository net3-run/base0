-- audit/audit_log/action_id.sql
-- Intern an action label into public.audit_action.
CREATE OR REPLACE FUNCTION audit_log_action_id(p_name TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.audit_action (val)
  VALUES (p_name)
  ON CONFLICT (val) DO SELECT
  RETURNING id;
$$;

-- audit/audit_log/add.sql
-- Atomically intern p_action and insert a audit_log audit row.
CREATE OR REPLACE FUNCTION audit_log_add(
  p_uid u64,
  p_device_id u64,
  p_action TEXT,
  p_op_id u64,
  p_ip INET,
  p_val BYTEA
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH act AS (
    INSERT INTO public.audit_action (val)
    VALUES (p_action)
    ON CONFLICT (val) DO SELECT
    RETURNING id
  )
  INSERT INTO public.audit_log (uid, device_id, action_id, op_id, ip, val)
  SELECT p_uid, p_device_id, act.id, p_op_id, p_ip, p_val
  FROM act
  RETURNING id;
$$;

-- audit/audit_log/by_action.sql
-- Keyset-paginated audit timeline filtered by action name without extra Sort node.
-- @stream
CREATE OR REPLACE FUNCTION audit_log_by_action(p_action TEXT)
RETURNS TABLE(
  id u64,
  uid u64,
  device_id u64,
  action_id u64,
  action TEXT,
  op_id u64,
  ts u64,
  ip INET,
  val BYTEA,
  dispatch u8,
  org_id u64,
  project_id u64,
  site_id u64
)
LANGUAGE sql
STABLE
AS $$
  SELECT l.id, l.uid, l.device_id, l.action_id, p_action AS action, l.op_id, l.ts, l.ip, l.val, l.dispatch, l.org_id, l.project_id, l.site_id
  FROM public.audit_log AS l
  WHERE l.action_id = (SELECT act.id FROM public.audit_action AS act WHERE act.val = p_action)
  ORDER BY l.ts DESC, l.id DESC;
$$;

-- audit/audit_log/by_device.sql
-- Keyset-paginated audit timeline for p_device_id (uses partial audit_log_device_ts_idx).
-- @stream
CREATE OR REPLACE FUNCTION audit_log_by_device(p_device_id u64)
RETURNS TABLE(
  id u64,
  uid u64,
  device_id u64,
  action_id u64,
  action TEXT,
  op_id u64,
  ts u64,
  ip INET,
  val BYTEA,
  dispatch u8,
  org_id u64,
  project_id u64,
  site_id u64
)
LANGUAGE sql
STABLE
AS $$
  SELECT l.id, l.uid, l.device_id, l.action_id, a.val AS action, l.op_id, l.ts, l.ip, l.val, l.dispatch, l.org_id, l.project_id, l.site_id
  FROM public.audit_log AS l
  JOIN public.audit_action AS a ON a.id = l.action_id
  WHERE l.device_id > 0::u64
    AND l.device_id = p_device_id
  ORDER BY l.ts DESC, l.id DESC;
$$;

-- audit/audit_log/by_ip.sql
-- Keyset-paginated audit timeline for client IP (uses partial audit_log_ip_ts_idx).
-- @stream
CREATE OR REPLACE FUNCTION audit_log_by_ip(p_ip INET)
RETURNS TABLE(
  id u64,
  uid u64,
  device_id u64,
  action_id u64,
  action TEXT,
  op_id u64,
  ts u64,
  ip INET,
  val BYTEA,
  dispatch u8,
  org_id u64,
  project_id u64,
  site_id u64
)
LANGUAGE sql
STABLE
AS $$
  SELECT l.id, l.uid, l.device_id, l.action_id, a.val AS action, l.op_id, l.ts, l.ip, l.val, l.dispatch, l.org_id, l.project_id, l.site_id
  FROM public.audit_log AS l
  JOIN public.audit_action AS a ON a.id = l.action_id
  WHERE l.ip IS NOT NULL
    AND l.ip = p_ip
  ORDER BY l.ts DESC, l.id DESC;
$$;

-- audit/audit_log/by_op.sql
-- Keyset-paginated audit timeline for operator p_op_id (uses partial audit_log_op_ts_idx).
-- @stream
CREATE OR REPLACE FUNCTION audit_log_by_op(p_op_id u64)
RETURNS TABLE(
  id u64,
  uid u64,
  device_id u64,
  action_id u64,
  action TEXT,
  op_id u64,
  ts u64,
  ip INET,
  val BYTEA,
  dispatch u8,
  org_id u64,
  project_id u64,
  site_id u64
)
LANGUAGE sql
STABLE
AS $$
  SELECT l.id, l.uid, l.device_id, l.action_id, a.val AS action, l.op_id, l.ts, l.ip, l.val, l.dispatch, l.org_id, l.project_id, l.site_id
  FROM public.audit_log AS l
  JOIN public.audit_action AS a ON a.id = l.action_id
  WHERE l.op_id > 0::u64
    AND l.op_id = p_op_id
  ORDER BY l.ts DESC, l.id DESC;
$$;

-- audit/audit_log/by_uid.sql
-- Keyset-paginated audit timeline for p_uid.
-- @stream
CREATE OR REPLACE FUNCTION audit_log_by_uid(p_uid u64)
RETURNS TABLE(
  id u64,
  uid u64,
  device_id u64,
  action_id u64,
  action TEXT,
  op_id u64,
  ts u64,
  ip INET,
  val BYTEA,
  dispatch u8,
  org_id u64,
  project_id u64,
  site_id u64
)
LANGUAGE sql
STABLE
AS $$
  SELECT l.id, l.uid, l.device_id, l.action_id, a.val AS action, l.op_id, l.ts, l.ip, l.val, l.dispatch, l.org_id, l.project_id, l.site_id
  FROM public.audit_log AS l
  JOIN public.audit_action AS a ON a.id = l.action_id
  WHERE l.uid = p_uid
  ORDER BY l.ts DESC, l.id DESC;
$$;

-- audit/audit_log/purge_before.sql
-- Delete up to p_limit historical audit logs older than cutoff timestamp, returning deleted count.
CREATE OR REPLACE FUNCTION audit_log_purge_before(p_before_ts u64, p_limit BIGINT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT id
    FROM public.audit_log
    WHERE ts < p_before_ts
    ORDER BY ts ASC, id ASC
    LIMIT p_limit
  ),
  r AS (
    DELETE FROM public.audit_log AS l
    USING batch AS b
    WHERE l.id = b.id
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

-- fx/fx/add.sql
-- Only the authenticated rate publisher may submit a new observation.
CREATE OR REPLACE FUNCTION fx_add_apply(p_base_id u64, p_quote_id u64, p_window_ms u64, p_valid_ms u64, p_expires_ms u64, p_rate_e12 u128, p_source_ref TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('fx:' || p_base_id::TEXT, 0));
  WITH ok AS (
    SELECT p_base_id AS base_id
    WHERE p_base_id <> p_quote_id AND p_window_ms <= p_valid_ms AND p_valid_ms < p_expires_ms
      AND NOT EXISTS(SELECT 1 FROM public.fx_rate
        WHERE base_id = p_base_id AND quote_id = p_quote_id AND valid_ms >= p_window_ms)
      AND p_rate_e12 > 0::u128 AND p_source_ref <> ''
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_base_id AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_quote_id AND enabled = 1::u8)
  )
  INSERT INTO public.fx_rate (base_id, quote_id, valid_ms, expires_ms, rate_e12, source_ref)
  SELECT ok.base_id, p_quote_id, p_valid_ms, p_expires_ms, p_rate_e12, p_source_ref
  FROM ok
  ON CONFLICT (base_id, quote_id, valid_ms) DO NOTHING
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.fx_add_apply(u64, u64, u64, u64, u64, u128, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.fx_add_audit AS SELECT NULL::u64 AS p_base_id, NULL::u64 AS p_quote_id, NULL::u64 AS p_window_ms, NULL::u64 AS p_valid_ms, NULL::u64 AS p_expires_ms, NULL::u128 AS p_rate_e12, NULL::TEXT AS p_source_ref, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.fx_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.fx_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'fx_add'), public.audit_log_action_id('fx_add'));
BEGIN
  NEW.result := public.fx_add_apply(NEW.p_base_id, NEW.p_quote_id, NEW.p_window_ms, NEW.p_valid_ms, NEW.p_expires_ms, NEW.p_rate_e12, NEW.p_source_ref);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER fx_add_trigger INSTEAD OF INSERT ON public.fx_add_audit
FOR EACH ROW EXECUTE FUNCTION public.fx_add_trigger();
CREATE OR REPLACE FUNCTION public.fx_add(p_base_id u64, p_quote_id u64, p_window_ms u64, p_valid_ms u64, p_expires_ms u64, p_rate_e12 u128, p_source_ref TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.fx_add_audit (p_base_id, p_quote_id, p_window_ms, p_valid_ms, p_expires_ms, p_rate_e12, p_source_ref) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING result;
$$;

-- fx/fx/at.sql
-- Pick the latest observation first, even if an older rate has not yet expired.
CREATE OR REPLACE FUNCTION fx_at(p_base_id u64, p_quote_id u64, p_now_ms u64)
RETURNS TABLE(id u64, rate_e12 u128, expires_ms u64, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT r.id, r.rate_e12, r.expires_ms, r.source_ref
  FROM public.fx_rate AS r
  WHERE r.id = (
    SELECT f.id FROM public.fx_rate AS f
    WHERE f.base_id = p_base_id AND f.quote_id = p_quote_id AND f.valid_ms <= p_now_ms
    ORDER BY f.valid_ms DESC LIMIT 1
  ) AND r.expires_ms > p_now_ms
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_base_id AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_quote_id AND enabled = 1::u8);
$$;

-- fx/fx/currency_disable.sql
CREATE OR REPLACE FUNCTION fx_currency_disable_apply(p_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.fx_currency SET enabled = 0::u8
    WHERE id = p_id AND enabled = 1::u8 RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.fx_currency_disable_apply(u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.fx_currency_disable_audit AS SELECT NULL::u64 AS p_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.fx_currency_disable_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.fx_currency_disable_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'fx_currency_disable'), public.audit_log_action_id('fx_currency_disable'));
BEGIN
  NEW.result := public.fx_currency_disable_apply(NEW.p_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER fx_currency_disable_trigger INSTEAD OF INSERT ON public.fx_currency_disable_audit
FOR EACH ROW EXECUTE FUNCTION public.fx_currency_disable_trigger();
CREATE OR REPLACE FUNCTION public.fx_currency_disable(p_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.fx_currency_disable_audit (p_id) VALUES ($1) RETURNING result;
$$;

-- fx/fx/currency_enable.sql
CREATE OR REPLACE FUNCTION fx_currency_enable_apply(p_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.fx_currency SET enabled = 1::u8
    WHERE id = p_id AND enabled = 0::u8 RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.fx_currency_enable_apply(u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.fx_currency_enable_audit AS SELECT NULL::u64 AS p_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.fx_currency_enable_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.fx_currency_enable_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'fx_currency_enable'), public.audit_log_action_id('fx_currency_enable'));
BEGIN
  NEW.result := public.fx_currency_enable_apply(NEW.p_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER fx_currency_enable_trigger INSTEAD OF INSERT ON public.fx_currency_enable_audit
FOR EACH ROW EXECUTE FUNCTION public.fx_currency_enable_trigger();
CREATE OR REPLACE FUNCTION public.fx_currency_enable(p_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.fx_currency_enable_audit (p_id) VALUES ($1) RETURNING result;
$$;

-- fx/fx/currency_get.sql
CREATE OR REPLACE FUNCTION fx_currency_get(p_code TEXT)
RETURNS TABLE(id u64, minor_digits u8, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.id, c.minor_digits, c.enabled FROM public.fx_currency AS c WHERE c.code = p_code;
$$;

-- fx/fx/currency_li.sql
-- @bounded
CREATE OR REPLACE FUNCTION fx_currency_li()
RETURNS TABLE(id u64, code TEXT, minor_digits u8, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.id, c.code, c.minor_digits, c.enabled FROM public.fx_currency AS c ORDER BY c.id ASC;
$$;

-- fx/fx/currency_seed.sql
-- Stable internal IDs. Repeated installation preserves each site's enabled currencies.
CREATE OR REPLACE FUNCTION fx_currency_seed()
RETURNS void
LANGUAGE sql
AS $$
  WITH c0 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (1::u64, 'USD', 2::u8, 1::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c1 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (2::u64, 'CNY', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c2 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (3::u64, 'EUR', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c3 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (4::u64, 'GBP', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c4 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (5::u64, 'JPY', 0::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c5 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (6::u64, 'HKD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c6 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (7::u64, 'SGD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c7 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (8::u64, 'CAD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c8 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (9::u64, 'AUD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c9 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (10::u64, 'CHF', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c10 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (11::u64, 'KRW', 0::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  )
  INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (12::u64, 'INR', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING;
$$;

-- fx/fx/get.sql
CREATE OR REPLACE FUNCTION fx_get(p_id u64)
RETURNS TABLE(base_id u64, quote_id u64, valid_ms u64, expires_ms u64, rate_e12 u128, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT r.base_id, r.quote_id, r.valid_ms, r.expires_ms, r.rate_e12, r.source_ref
  FROM public.fx_rate AS r WHERE r.id = p_id;
$$;

-- fx/fx/history.sql
-- Page backwards using the last valid_ms as the exclusive cursor.
CREATE OR REPLACE FUNCTION fx_history(p_base_id u64, p_quote_id u64, p_before_ms u64)
RETURNS TABLE(id u64, valid_ms u64, expires_ms u64, rate_e12 u128, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT f.id, f.valid_ms, f.expires_ms, f.rate_e12, f.source_ref
  FROM public.fx_rate AS f
  WHERE f.base_id = p_base_id AND f.quote_id = p_quote_id AND f.valid_ms < p_before_ms
  ORDER BY f.valid_ms DESC LIMIT 50;
$$;

-- iam/iam_admin/li.sql
-- List administrators ordered by descending role then ascending uid.
-- @bounded
CREATE OR REPLACE FUNCTION iam_admin_li()
RETURNS TABLE(uid u64, op_id u64, ts u64, role u8)
LANGUAGE sql
STABLE
AS $$
  SELECT a.uid, a.op_id, a.ts, a.role
  FROM public.iam_admin AS a
  ORDER BY a.role DESC, a.uid ASC;
$$;

-- iam/iam_admin/rm.sql
-- Revoke a site-local administrator record by uid.
CREATE OR REPLACE FUNCTION iam_admin_rm_apply(p_uid u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    DELETE FROM public.iam_admin
    WHERE uid = p_uid
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.iam_admin_rm_apply(u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_admin_rm_audit AS SELECT NULL::u64 AS p_uid, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.iam_admin_rm_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_admin_rm_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_admin_rm'), public.audit_log_action_id('iam_admin_rm'));
BEGIN
  NEW.result := public.iam_admin_rm_apply(NEW.p_uid);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_admin_rm_trigger INSTEAD OF INSERT ON public.iam_admin_rm_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_admin_rm_trigger();
CREATE OR REPLACE FUNCTION public.iam_admin_rm(p_uid u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.iam_admin_rm_audit (p_uid) VALUES ($1) RETURNING result;
$$;

-- iam/iam_admin/role.sql
-- Lookup administrator role for p_uid via admin_pkey.
CREATE OR REPLACE FUNCTION iam_admin_role(p_uid u64)
RETURNS u8
LANGUAGE sql
STABLE
AS $$
  SELECT a.role
  FROM public.iam_admin AS a
  WHERE a.uid = p_uid;
$$;

-- iam/iam_admin/set.sql
-- Upsert a site-local administrator privilege record.
CREATE OR REPLACE FUNCTION iam_admin_set_apply(p_uid u64, p_op_id u64, p_role u8)
RETURNS void
LANGUAGE sql
AS $$
  INSERT INTO public.iam_admin (uid, op_id, role)
  VALUES (p_uid, p_op_id, p_role)
  ON CONFLICT (uid) DO UPDATE
  SET op_id = EXCLUDED.op_id,
      ts = EXCLUDED.ts,
      role = EXCLUDED.role;
$$;

REVOKE ALL ON FUNCTION public.iam_admin_set_apply(u64, u64, u8) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_admin_set_audit AS SELECT NULL::u64 AS p_uid, NULL::u64 AS p_op_id, NULL::u8 AS p_role WHERE false;
REVOKE ALL ON public.iam_admin_set_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_admin_set_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_admin_set'), public.audit_log_action_id('iam_admin_set'));
BEGIN
  PERFORM public.iam_admin_set_apply(NEW.p_uid, NEW.p_op_id, NEW.p_role);
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, NEW.p_op_id, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_admin_set_trigger INSTEAD OF INSERT ON public.iam_admin_set_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_admin_set_trigger();
CREATE OR REPLACE FUNCTION public.iam_admin_set(p_uid u64, p_op_id u64, p_role u8) RETURNS void
LANGUAGE sql AS $$
  INSERT INTO public.iam_admin_set_audit (p_uid, p_op_id, p_role) VALUES ($1, $2, $3);
$$;

-- iam/iam_agent/get.sql
-- Fetch User-Agent string by agent id.
CREATE OR REPLACE FUNCTION iam_agent_get(p_id u64)
RETURNS TEXT
LANGUAGE sql
STABLE
AS $$
  SELECT a.val
  FROM public.iam_agent AS a
  WHERE a.id = p_id;
$$;

-- iam/iam_agent/id_by_hash.sql
-- Resolve agent id from its 128-bit hash.
CREATE OR REPLACE FUNCTION iam_agent_id_by_hash(p_hash u128)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT a.id
  FROM public.iam_agent AS a
  WHERE a.hash = p_hash;
$$;

-- iam/iam_agent/intern.sql
-- Intern a deduplicated User-Agent string by 128-bit hash using PG 19 DO SELECT.
CREATE OR REPLACE FUNCTION iam_agent_intern_apply(p_hash u128, p_val TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.iam_agent (hash, val)
  VALUES (p_hash, p_val)
  ON CONFLICT (hash) DO SELECT
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.iam_agent_intern_apply(u128, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_agent_intern_audit AS SELECT NULL::u128 AS p_hash, NULL::TEXT AS p_val, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_agent_intern_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_agent_intern_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_agent_intern'), public.audit_log_action_id('iam_agent_intern'));
BEGIN
  NEW.result := public.iam_agent_intern_apply(NEW.p_hash, NEW.p_val);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_agent_intern_trigger INSTEAD OF INSERT ON public.iam_agent_intern_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_agent_intern_trigger();
CREATE OR REPLACE FUNCTION public.iam_agent_intern(p_hash u128, p_val TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_agent_intern_audit (p_hash, p_val) VALUES ($1, $2) RETURNING result;
$$;

-- iam/iam_device/add.sql
-- audit device_id=result
-- Register a new client device credential bound to p_agent_id.
CREATE OR REPLACE FUNCTION iam_device_add_apply(p_agent_id u64, p_token BYTEA)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.iam_device (agent_id, token)
  VALUES (p_agent_id, p_token)
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.iam_device_add_apply(u64, BYTEA) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_device_add_audit AS SELECT NULL::u64 AS p_agent_id, NULL::BYTEA AS p_token, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_device_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_device_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_device_add'), public.audit_log_action_id('iam_device_add'));
BEGIN
  NEW.result := public.iam_device_add_apply(NEW.p_agent_id, NEW.p_token);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, NEW.result, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_device_add_trigger INSTEAD OF INSERT ON public.iam_device_add_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_device_add_trigger();
CREATE OR REPLACE FUNCTION public.iam_device_add(p_agent_id u64, p_token BYTEA) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_device_add_audit (p_agent_id, p_token) VALUES ($1, $2) RETURNING result;
$$;

-- iam/iam_device/by_token.sql
-- Authenticate device by its 32-byte token.
CREATE OR REPLACE FUNCTION iam_device_by_token(p_token BYTEA)
RETURNS TABLE(id u64, agent_id u64)
LANGUAGE sql
STABLE
AS $$
  SELECT d.id, d.agent_id
  FROM public.iam_device AS d
  WHERE d.token = p_token;
$$;

-- iam/iam_device/rm.sql
-- Atomically remove a client device credential and its active/historical session slots.
CREATE OR REPLACE FUNCTION iam_device_rm_apply(p_device_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH
    _rm_signed AS (DELETE FROM public.iam_signed WHERE device_id = p_device_id
      AND EXISTS(SELECT 1 FROM public.iam_device WHERE id = p_device_id)),
    r AS (
      DELETE FROM public.iam_device
      WHERE id = p_device_id
      RETURNING 1
    )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.iam_device_rm_apply(u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_device_rm_audit AS SELECT NULL::u64 AS p_device_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.iam_device_rm_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_device_rm_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_device_rm'), public.audit_log_action_id('iam_device_rm'));
BEGIN
  NEW.result := public.iam_device_rm_apply(NEW.p_device_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, NEW.p_device_id, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_device_rm_trigger INSTEAD OF INSERT ON public.iam_device_rm_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_device_rm_trigger();
CREATE OR REPLACE FUNCTION public.iam_device_rm(p_device_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.iam_device_rm_audit (p_device_id) VALUES ($1) RETURNING result;
$$;

-- iam/iam_device/set_agent.sql
-- Update observed User-Agent id on an existing device.
CREATE OR REPLACE FUNCTION iam_device_set_agent_apply(p_device_id u64, p_agent_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_device
    SET agent_id = p_agent_id
    WHERE id = p_device_id
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.iam_device_set_agent_apply(u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_device_set_agent_audit AS SELECT NULL::u64 AS p_device_id, NULL::u64 AS p_agent_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.iam_device_set_agent_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_device_set_agent_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_device_set_agent'), public.audit_log_action_id('iam_device_set_agent'));
BEGIN
  NEW.result := public.iam_device_set_agent_apply(NEW.p_device_id, NEW.p_agent_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, NEW.p_device_id, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_device_set_agent_trigger INSTEAD OF INSERT ON public.iam_device_set_agent_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_device_set_agent_trigger();
CREATE OR REPLACE FUNCTION public.iam_device_set_agent(p_device_id u64, p_agent_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.iam_device_set_agent_audit (p_device_id, p_agent_id) VALUES ($1, $2) RETURNING result;
$$;

-- iam/iam_mail/bind.sql
-- Intern host + mail and bind to p_uid with monotonic primary ts.
-- Returns NULL when the email address is already owned by another user.
CREATE OR REPLACE FUNCTION iam_mail_bind_apply(p_uid u64, p_host TEXT, p_prefix TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('user_mail:' || p_uid::TEXT, 0)
  );
  WITH h AS (
    INSERT INTO public.iam_host (val)
    VALUES (p_host)
    ON CONFLICT (val) DO SELECT
    RETURNING id
  ),
  m AS (
    INSERT INTO public.iam_mail (host_id, prefix)
    SELECT h.id, p_prefix FROM h
    ON CONFLICT (host_id, prefix) DO SELECT
    RETURNING id
  ),
  next_ts AS (
    SELECT GREATEST(
      FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64,
      COALESCE((SELECT MAX(um.ts) FROM public.iam_user_mail AS um WHERE um.uid = p_uid), 0::u64) + 1::u64
    ) AS ts
  )
  INSERT INTO public.iam_user_mail (uid, mail_id, ts)
  SELECT p_uid, m.id, next_ts.ts
  FROM m, next_ts
  ON CONFLICT (mail_id) DO UPDATE
  SET ts = EXCLUDED.ts
  WHERE public.iam_user_mail.uid = EXCLUDED.uid
  RETURNING mail_id;
$$;

REVOKE ALL ON FUNCTION public.iam_mail_bind_apply(u64, TEXT, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_mail_bind_audit AS SELECT NULL::u64 AS p_uid, NULL::TEXT AS p_host, NULL::TEXT AS p_prefix, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_mail_bind_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_mail_bind_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_mail_bind'), public.audit_log_action_id('iam_mail_bind'));
BEGIN
  NEW.result := public.iam_mail_bind_apply(NEW.p_uid, NEW.p_host, NEW.p_prefix);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_mail_bind_trigger INSTEAD OF INSERT ON public.iam_mail_bind_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_mail_bind_trigger();
CREATE OR REPLACE FUNCTION public.iam_mail_bind(p_uid u64, p_host TEXT, p_prefix TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_mail_bind_audit (p_uid, p_host, p_prefix) VALUES ($1, $2, $3) RETURNING result;
$$;

-- iam/iam_mail/intern.sql
-- Intern a normalized lowercase email address into host and mail.
CREATE OR REPLACE FUNCTION iam_mail_intern_apply(p_host TEXT, p_prefix TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH h AS (
    INSERT INTO public.iam_host (val)
    VALUES (p_host)
    ON CONFLICT (val) DO SELECT
    RETURNING id
  )
  INSERT INTO public.iam_mail (host_id, prefix)
  SELECT h.id, p_prefix FROM h
  ON CONFLICT (host_id, prefix) DO SELECT
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.iam_mail_intern_apply(TEXT, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_mail_intern_audit AS SELECT NULL::TEXT AS p_host, NULL::TEXT AS p_prefix, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_mail_intern_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_mail_intern_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_mail_intern'), public.audit_log_action_id('iam_mail_intern'));
BEGIN
  NEW.result := public.iam_mail_intern_apply(NEW.p_host, NEW.p_prefix);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_mail_intern_trigger INSTEAD OF INSERT ON public.iam_mail_intern_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_mail_intern_trigger();
CREATE OR REPLACE FUNCTION public.iam_mail_intern(p_host TEXT, p_prefix TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_mail_intern_audit (p_host, p_prefix) VALUES ($1, $2) RETURNING result;
$$;

-- iam/iam_mail/li.sql
-- List all bound email addresses for p_uid ordered by primary priority.
-- @bounded
CREATE OR REPLACE FUNCTION iam_mail_li(p_uid u64)
RETURNS TABLE(mail_id u64, addr TEXT, ts u64)
LANGUAGE sql
STABLE
AS $$
  SELECT um.mail_id, (m.prefix || '@' || h.val) AS addr, um.ts
  FROM public.iam_user_mail AS um
  JOIN public.iam_mail AS m ON m.id = um.mail_id
  JOIN public.iam_host AS h ON h.id = m.host_id
  WHERE um.uid = p_uid
  ORDER BY um.ts DESC, um.mail_id DESC;
$$;

-- iam/iam_mail/primary.sql
-- Fetch current primary email address for p_uid.
CREATE OR REPLACE FUNCTION iam_mail_primary(p_uid u64)
RETURNS TABLE(mail_id u64, addr TEXT, ts u64)
LANGUAGE sql
STABLE
AS $$
  SELECT um.mail_id, (m.prefix || '@' || h.val) AS addr, um.ts
  FROM public.iam_user_mail AS um
  JOIN public.iam_mail AS m ON m.id = um.mail_id
  JOIN public.iam_host AS h ON h.id = m.host_id
  WHERE um.uid = p_uid
  ORDER BY um.ts DESC, um.mail_id DESC
  LIMIT 1;
$$;

-- iam/iam_mail/set_primary.sql
-- Promote a bound mail_id to primary for p_uid with monotonic ts.
CREATE OR REPLACE FUNCTION iam_mail_set_primary_apply(p_uid u64, p_mail_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('user_mail:' || p_uid::TEXT, 0)
  );
  WITH next_ts AS (
    SELECT GREATEST(
      FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64,
      COALESCE((SELECT MAX(um.ts) FROM public.iam_user_mail AS um WHERE um.uid = p_uid), 0::u64) + 1::u64
    ) AS ts
  ),
  r AS (
    UPDATE public.iam_user_mail AS um
    SET ts = next_ts.ts
    FROM next_ts
    WHERE um.uid = p_uid
      AND um.mail_id = p_mail_id
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.iam_mail_set_primary_apply(u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_mail_set_primary_audit AS SELECT NULL::u64 AS p_uid, NULL::u64 AS p_mail_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.iam_mail_set_primary_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_mail_set_primary_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_mail_set_primary'), public.audit_log_action_id('iam_mail_set_primary'));
BEGIN
  NEW.result := public.iam_mail_set_primary_apply(NEW.p_uid, NEW.p_mail_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_mail_set_primary_trigger INSTEAD OF INSERT ON public.iam_mail_set_primary_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_mail_set_primary_trigger();
CREATE OR REPLACE FUNCTION public.iam_mail_set_primary(p_uid u64, p_mail_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.iam_mail_set_primary_audit (p_uid, p_mail_id) VALUES ($1, $2) RETURNING result;
$$;

-- iam/iam_mail/uid_by_addr.sql
-- Resolve owning uid for a normalized email address.
CREATE OR REPLACE FUNCTION iam_mail_uid_by_addr(p_host TEXT, p_prefix TEXT)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT um.uid
  FROM public.iam_host AS h
  JOIN public.iam_mail AS m ON m.host_id = h.id
  JOIN public.iam_user_mail AS um ON um.mail_id = m.id
  WHERE h.val = p_host
    AND m.prefix = p_prefix;
$$;

-- iam/iam_mail/unbind.sql
-- Unbind a normalized email address from p_uid.
CREATE OR REPLACE FUNCTION iam_mail_unbind_apply(p_uid u64, p_host TEXT, p_prefix TEXT)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    DELETE FROM public.iam_user_mail AS um
    USING public.iam_mail AS m, public.iam_host AS h
    WHERE um.uid = p_uid
      AND um.mail_id = m.id
      AND m.host_id = h.id
      AND h.val = p_host
      AND m.prefix = p_prefix
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.iam_mail_unbind_apply(u64, TEXT, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_mail_unbind_audit AS SELECT NULL::u64 AS p_uid, NULL::TEXT AS p_host, NULL::TEXT AS p_prefix, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.iam_mail_unbind_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_mail_unbind_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_mail_unbind'), public.audit_log_action_id('iam_mail_unbind'));
BEGIN
  NEW.result := public.iam_mail_unbind_apply(NEW.p_uid, NEW.p_host, NEW.p_prefix);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_mail_unbind_trigger INSTEAD OF INSERT ON public.iam_mail_unbind_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_mail_unbind_trigger();
CREATE OR REPLACE FUNCTION public.iam_mail_unbind(p_uid u64, p_host TEXT, p_prefix TEXT) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.iam_mail_unbind_audit (p_uid, p_host, p_prefix) VALUES ($1, $2, $3) RETURNING result;
$$;

-- iam/iam_signed/cur_uid.sql
-- Hot-path auth lookup for the currently active uid on p_device_id.
CREATE OR REPLACE FUNCTION iam_signed_cur_uid(p_device_id u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT s.uid
  FROM public.iam_signed AS s
  WHERE s.device_id = p_device_id
    AND s.ts > 0::u64
  ORDER BY s.ts DESC, s.id DESC
  LIMIT 1;
$$;

-- iam/iam_signed/device_li.sql
-- List active devices for p_uid deterministically.
-- @bounded
CREATE OR REPLACE FUNCTION iam_signed_device_li(p_uid u64)
RETURNS TABLE(device_id u64, ts u64)
LANGUAGE sql
STABLE
AS $$
  SELECT s.device_id, s.ts
  FROM public.iam_signed AS s
  WHERE s.uid = p_uid
    AND s.ts > 0::u64
  ORDER BY s.ts DESC, s.id DESC;
$$;

-- iam/iam_signed/history_uid_li.sql
-- List historical signed-out accounts on p_device_id.
-- @bounded
-- @max_limit 4096
CREATE OR REPLACE FUNCTION iam_signed_history_uid_li(p_device_id u64)
RETURNS SETOF u64
LANGUAGE sql
STABLE
AS $$
  SELECT s.uid
  FROM public.iam_signed AS s
  WHERE s.device_id = p_device_id
    AND s.ts = 0::u64
  ORDER BY s.id DESC;
$$;

-- iam/iam_signed/sign_in.sql
-- Sign in or switch active account on a device with monotonic ts ordering.
CREATE OR REPLACE FUNCTION iam_signed_sign_in_apply(p_device_id u64, p_uid u64)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('signed:' || p_device_id::TEXT, 0)
  );
  WITH next_ts AS (
    SELECT GREATEST(
      FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64,
      COALESCE(
        (SELECT MAX(s.ts) FROM public.iam_signed AS s WHERE s.device_id = p_device_id AND s.ts > 0::u64),
        0::u64
      ) + 1::u64
    ) AS ts
  )
  INSERT INTO public.iam_signed (device_id, uid, ts)
  SELECT p_device_id, p_uid, next_ts.ts
  FROM next_ts
  ON CONFLICT (device_id, uid) DO UPDATE
  SET ts = EXCLUDED.ts
  RETURNING ts;
$$;

REVOKE ALL ON FUNCTION public.iam_signed_sign_in_apply(u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_signed_sign_in_audit AS SELECT NULL::u64 AS p_device_id, NULL::u64 AS p_uid, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_signed_sign_in_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_signed_sign_in_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_signed_sign_in'), public.audit_log_action_id('iam_signed_sign_in'));
BEGIN
  NEW.result := public.iam_signed_sign_in_apply(NEW.p_device_id, NEW.p_uid);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, NEW.p_device_id, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_signed_sign_in_trigger INSTEAD OF INSERT ON public.iam_signed_sign_in_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_signed_sign_in_trigger();
CREATE OR REPLACE FUNCTION public.iam_signed_sign_in(p_device_id u64, p_uid u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_signed_sign_in_audit (p_device_id, p_uid) VALUES ($1, $2) RETURNING result;
$$;

-- iam/iam_signed/sign_out.sql
-- Sign out a single uid on a device by resetting ts = 0 while preserving history slot.
CREATE OR REPLACE FUNCTION iam_signed_sign_out_apply(p_device_id u64, p_uid u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_signed
    SET ts = 0::u64
    WHERE device_id = p_device_id
      AND uid = p_uid
      AND ts > 0::u64
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.iam_signed_sign_out_apply(u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_signed_sign_out_audit AS SELECT NULL::u64 AS p_device_id, NULL::u64 AS p_uid, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.iam_signed_sign_out_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_signed_sign_out_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_signed_sign_out'), public.audit_log_action_id('iam_signed_sign_out'));
BEGIN
  NEW.result := public.iam_signed_sign_out_apply(NEW.p_device_id, NEW.p_uid);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, NEW.p_device_id, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_signed_sign_out_trigger INSTEAD OF INSERT ON public.iam_signed_sign_out_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_signed_sign_out_trigger();
CREATE OR REPLACE FUNCTION public.iam_signed_sign_out(p_device_id u64, p_uid u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.iam_signed_sign_out_audit (p_device_id, p_uid) VALUES ($1, $2) RETURNING result;
$$;

-- iam/iam_signed/sign_out_device.sql
-- audit count
-- Sign out all active accounts on p_device_id, returning deactivated count.
CREATE OR REPLACE FUNCTION iam_signed_sign_out_device_apply(p_device_id u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_signed
    SET ts = 0::u64
    WHERE device_id = p_device_id
      AND ts > 0::u64
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

REVOKE ALL ON FUNCTION public.iam_signed_sign_out_device_apply(u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_signed_sign_out_device_audit AS SELECT NULL::u64 AS p_device_id, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_signed_sign_out_device_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_signed_sign_out_device_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_signed_sign_out_device'), public.audit_log_action_id('iam_signed_sign_out_device'));
BEGIN
  NEW.result := public.iam_signed_sign_out_device_apply(NEW.p_device_id);
  IF NEW.result IS NULL OR NEW.result = 0::u64 THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, NEW.p_device_id, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_signed_sign_out_device_trigger INSTEAD OF INSERT ON public.iam_signed_sign_out_device_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_signed_sign_out_device_trigger();
CREATE OR REPLACE FUNCTION public.iam_signed_sign_out_device(p_device_id u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_signed_sign_out_device_audit (p_device_id) VALUES ($1) RETURNING result;
$$;

-- iam/iam_signed/sign_out_uid.sql
-- audit count
-- Force sign out p_uid across all active devices, returning deactivated count.
CREATE OR REPLACE FUNCTION iam_signed_sign_out_uid_apply(p_uid u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_signed
    SET ts = 0::u64
    WHERE uid = p_uid
      AND ts > 0::u64
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;

REVOKE ALL ON FUNCTION public.iam_signed_sign_out_uid_apply(u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_signed_sign_out_uid_audit AS SELECT NULL::u64 AS p_uid, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_signed_sign_out_uid_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_signed_sign_out_uid_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_signed_sign_out_uid'), public.audit_log_action_id('iam_signed_sign_out_uid'));
BEGIN
  NEW.result := public.iam_signed_sign_out_uid_apply(NEW.p_uid);
  IF NEW.result IS NULL OR NEW.result = 0::u64 THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_signed_sign_out_uid_trigger INSTEAD OF INSERT ON public.iam_signed_sign_out_uid_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_signed_sign_out_uid_trigger();
CREATE OR REPLACE FUNCTION public.iam_signed_sign_out_uid(p_uid u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_signed_sign_out_uid_audit (p_uid) VALUES ($1) RETURNING result;
$$;

-- iam/iam_signed/uid_li.sql
-- List active accounts on p_device_id (most recent first).
-- @bounded
-- @max_limit 4096
CREATE OR REPLACE FUNCTION iam_signed_uid_li(p_device_id u64)
RETURNS TABLE(uid u64, ts u64)
LANGUAGE sql
STABLE
AS $$
  SELECT s.uid, s.ts
  FROM public.iam_signed AS s
  WHERE s.device_id = p_device_id
    AND s.ts > 0::u64
  ORDER BY s.ts DESC, s.id DESC;
$$;

-- iam/iam_uid/add.sql
-- audit uid=result
-- Insert a new site-local user and return the allocated uid.
CREATE OR REPLACE FUNCTION iam_uid_add_apply(p_name TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.iam_uid (name)
  VALUES (p_name)
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.iam_uid_add_apply(TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_uid_add_audit AS SELECT NULL::TEXT AS p_name, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.iam_uid_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_uid_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_uid_add'), public.audit_log_action_id('iam_uid_add'));
BEGIN
  NEW.result := public.iam_uid_add_apply(NEW.p_name);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.result, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_uid_add_trigger INSTEAD OF INSERT ON public.iam_uid_add_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_uid_add_trigger();
CREATE OR REPLACE FUNCTION public.iam_uid_add(p_name TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.iam_uid_add_audit (p_name) VALUES ($1) RETURNING result;
$$;

-- iam/iam_uid/get.sql
-- Fetch a site-local user by uid.
CREATE OR REPLACE FUNCTION iam_uid_get(p_uid u64)
RETURNS TABLE(id u64, name TEXT)
LANGUAGE sql
STABLE
AS $$
  SELECT u.id, u.name
  FROM public.iam_uid AS u
  WHERE u.id = p_uid;
$$;

-- iam/iam_uid/rename.sql
-- Update a site-local user display name.
CREATE OR REPLACE FUNCTION iam_uid_rename_apply(p_uid u64, p_name TEXT)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_uid
    SET name = p_name
    WHERE id = p_uid
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.iam_uid_rename_apply(u64, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.iam_uid_rename_audit AS SELECT NULL::u64 AS p_uid, NULL::TEXT AS p_name, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.iam_uid_rename_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.iam_uid_rename_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'iam_uid_rename'), public.audit_log_action_id('iam_uid_rename'));
BEGIN
  NEW.result := public.iam_uid_rename_apply(NEW.p_uid, NEW.p_name);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER iam_uid_rename_trigger INSTEAD OF INSERT ON public.iam_uid_rename_audit
FOR EACH ROW EXECUTE FUNCTION public.iam_uid_rename_trigger();
CREATE OR REPLACE FUNCTION public.iam_uid_rename(p_uid u64, p_name TEXT) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.iam_uid_rename_audit (p_uid, p_name) VALUES ($1, $2) RETURNING result;
$$;

-- mig/mig/latest.sql
-- Fetch the highest applied migration version for a scope (0 = site, 1 = site0).
CREATE OR REPLACE FUNCTION mig_latest(p_scope u8)
RETURNS u32
LANGUAGE sql
STABLE
AS $$
  SELECT ver
  FROM public.mig
  WHERE scope = p_scope
  ORDER BY ver DESC
  LIMIT 1;
$$;

-- mig/mig/record.sql
-- Record an applied migration version for a scope (idempotent).
CREATE OR REPLACE FUNCTION mig_record(p_scope u8, p_ver u32)
RETURNS void
LANGUAGE sql
AS $$
  INSERT INTO public.mig (scope, ver)
  VALUES (p_scope, p_ver)
  ON CONFLICT (scope, ver) DO NOTHING;
$$;

-- org/org/joined.sql
-- @stream
CREATE OR REPLACE FUNCTION org_joined(p_uid u64)
RETURNS TABLE(org_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT m.org_id FROM public.org_member AS m
  WHERE m.uid = p_uid ORDER BY m.org_id ASC;
$$;

-- org/org/owned.sql
-- @stream
CREATE OR REPLACE FUNCTION org_owned(p_uid u64)
RETURNS TABLE(id u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT t.id, t.name FROM public.org AS t
  WHERE t.owner_uid = p_uid ORDER BY t.id ASC;
$$;

-- org/org_project/bind.sql
CREATE OR REPLACE FUNCTION org_project_bind_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_ref_set u8, p_ref_id u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_project_id AS project_id
    WHERE p_engine <> '' AND (p_ref_set = 1::u8 OR (p_ref_set = 0::u8 AND p_ref_id = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND (EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
        OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
          AND (m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org_project_member
            WHERE project_id = p_project_id AND member_id = m.id AND role = 3::u8))))
  )
  INSERT INTO public.org_project_db (org_id, first_period, project_id, origin, engine, db_id, ref_set, ref_id)
  SELECT p_org_id, 0::u32, allowed.project_id, p_origin, p_engine, p_db_id, p_ref_set, p_ref_id FROM allowed
  ON CONFLICT (origin, engine, db_id) DO UPDATE SET project_id = EXCLUDED.project_id
  WHERE public.org_project_db.project_id = EXCLUDED.project_id
    AND public.org_project_db.ref_set = EXCLUDED.ref_set AND public.org_project_db.ref_id = EXCLUDED.ref_id
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.org_project_bind_apply(u64, u64, u64, u64, TEXT, u64, u8, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_bind_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_project_id, NULL::u64 AS p_origin, NULL::TEXT AS p_engine, NULL::u64 AS p_db_id, NULL::u8 AS p_ref_set, NULL::u64 AS p_ref_id, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.org_project_bind_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_bind_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_bind'), public.audit_log_action_id('org_project_bind'));
BEGIN
  NEW.result := public.org_project_bind_apply(NEW.p_actor, NEW.p_org_id, NEW.p_project_id, NEW.p_origin, NEW.p_engine, NEW.p_db_id, NEW.p_ref_set, NEW.p_ref_id);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_bind_trigger INSTEAD OF INSERT ON public.org_project_bind_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_bind_trigger();
CREATE OR REPLACE FUNCTION public.org_project_bind(p_actor u64, p_org_id u64, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_ref_set u8, p_ref_id u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.org_project_bind_audit (p_actor, p_org_id, p_project_id, p_origin, p_engine, p_db_id, p_ref_set, p_ref_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING result;
$$;

-- org/org_project/cap.sql
CREATE OR REPLACE FUNCTION org_project_cap(p_project_id u64)
RETURNS u64
LANGUAGE sql STABLE
AS $$
  SELECT p.cap_minor FROM public.org_project AS p WHERE p.id = p_project_id;
$$;

-- org/org_project/claim.sql
-- Recover a pending request without releasing its name or allocating another resource.
CREATE OR REPLACE FUNCTION org_project_claim_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_ticket_id u64, p_previous u64, p_member_id u64
)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.org_db_request SET member_id = p_member_id
    WHERE id = p_ticket_id AND project_id = p_project_id AND member_id = p_previous
      AND p_member_id <> p_previous
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.org_member WHERE id = p_member_id AND org_id = p_org_id AND uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db WHERE ticket_id = p_ticket_id)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.org_project_claim_apply(u64, u64, u64, u64, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_claim_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_project_id, NULL::u64 AS p_ticket_id, NULL::u64 AS p_previous, NULL::u64 AS p_member_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.org_project_claim_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_claim_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_claim'), public.audit_log_action_id('org_project_claim'));
BEGIN
  NEW.result := public.org_project_claim_apply(NEW.p_actor, NEW.p_org_id, NEW.p_project_id, NEW.p_ticket_id, NEW.p_previous, NEW.p_member_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_claim_trigger INSTEAD OF INSERT ON public.org_project_claim_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_claim_trigger();
CREATE OR REPLACE FUNCTION public.org_project_claim(p_actor u64, p_org_id u64, p_project_id u64, p_ticket_id u64, p_previous u64, p_member_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.org_project_claim_audit (p_actor, p_org_id, p_project_id, p_ticket_id, p_previous, p_member_id) VALUES ($1, $2, $3, $4, $5, $6) RETURNING result;
$$;

-- org/org_project/clear_cap.sql
CREATE OR REPLACE FUNCTION org_project_clear_cap_apply(p_actor u64, p_project_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH changed AS (
    UPDATE public.org_project SET cap_minor = NULL WHERE id = p_project_id
      AND EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = org_project.org_id AND o.owner_uid = p_actor)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.org_project_clear_cap_apply(u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_clear_cap_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_project_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.org_project_clear_cap_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_clear_cap_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_clear_cap'), public.audit_log_action_id('org_project_clear_cap'));
BEGIN
  NEW.result := public.org_project_clear_cap_apply(NEW.p_actor, NEW.p_project_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, 0::u64, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_clear_cap_trigger INSTEAD OF INSERT ON public.org_project_clear_cap_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_clear_cap_trigger();
CREATE OR REPLACE FUNCTION public.org_project_clear_cap(p_actor u64, p_project_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.org_project_clear_cap_audit (p_actor, p_project_id) VALUES ($1, $2) RETURNING result;
$$;

-- org/org_project/db_li.sql
-- @stream
CREATE OR REPLACE FUNCTION org_project_db_li(p_project_id u64)
RETURNS TABLE(id u64, origin u64, engine TEXT, db_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT r.id, r.origin, r.engine, r.db_id FROM public.org_project_db AS r
  WHERE r.project_id = p_project_id ORDER BY r.id ASC;
$$;

-- org/org_project/ensure.sql
-- audit project_id=result
CREATE OR REPLACE FUNCTION org_project_ensure_apply(p_org_id u64, p_uid u64, p_name TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_org_id AS org_id WHERE p_name <> '' AND (
      EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_uid)
      OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_uid AND role = 3::u8)
    )
  )
  INSERT INTO public.org_project (org_id, creator_uid, name)
  SELECT allowed.org_id, p_uid, p_name FROM allowed
  ON CONFLICT (org_id, name) DO SELECT RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.org_project_ensure_apply(u64, u64, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_ensure_audit AS SELECT NULL::u64 AS p_org_id, NULL::u64 AS p_uid, NULL::TEXT AS p_name, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.org_project_ensure_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_ensure_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_ensure'), public.audit_log_action_id('org_project_ensure'));
BEGIN
  NEW.result := public.org_project_ensure_apply(NEW.p_org_id, NEW.p_uid, NEW.p_name);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, NEW.p_org_id, NEW.result, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_ensure_trigger INSTEAD OF INSERT ON public.org_project_ensure_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_ensure_trigger();
CREATE OR REPLACE FUNCTION public.org_project_ensure(p_org_id u64, p_uid u64, p_name TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.org_project_ensure_audit (p_org_id, p_uid, p_name) VALUES ($1, $2, $3) RETURNING result;
$$;

-- org/org_project/finish.sql
CREATE OR REPLACE FUNCTION org_project_finish_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_ticket_id u64,
  p_origin u64, p_engine TEXT, p_db_id u64, p_ref_set u8, p_ref_id u64, p_first_period u32, p_from_s u64, p_until_s u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_project_id AS project_id
    WHERE p_first_period >= 197001::u32 AND p_first_period <= 999911::u32 AND p_db_id > 0::u64
      -- A wait for the payer lock may cross midnight. Reject and retry the same ticket.
      AND FLOOR(EXTRACT(EPOCH FROM clock_timestamp()))::BIGINT::u64 >= p_from_s
      AND FLOOR(EXTRACT(EPOCH FROM clock_timestamp()))::BIGINT::u64 < p_until_s
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS m
        WHERE m.id = p_member_id AND m.org_id = p_org_id AND m.uid = p_actor AND (
          m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          OR EXISTS(SELECT 1 FROM public.org_project_member WHERE project_id = p_project_id
            AND member_id = p_member_id AND role = 3::u8)))
      AND EXISTS(SELECT 1 FROM public.org_db_request AS t WHERE t.id = p_ticket_id
        AND t.project_id = p_project_id AND t.member_id = p_member_id AND t.origin = p_origin
        AND t.engine = p_engine AND t.ref_set = p_ref_set AND t.ref_id = p_ref_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db WHERE ticket_id = p_ticket_id)
  )
  INSERT INTO public.org_project_db (org_id, first_period, project_id, origin, engine, db_id, ref_set, ref_id, ticket_id)
  SELECT p_org_id, p_first_period, allowed.project_id, p_origin, p_engine, p_db_id, p_ref_set, p_ref_id, p_ticket_id FROM allowed
  ON CONFLICT (origin, engine, db_id) DO NOTHING RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.org_project_finish_apply(u64, u64, u64, u64, u64, u64, TEXT, u64, u8, u64, u32, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_finish_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_project_id, NULL::u64 AS p_member_id, NULL::u64 AS p_ticket_id, NULL::u64 AS p_origin, NULL::TEXT AS p_engine, NULL::u64 AS p_db_id, NULL::u8 AS p_ref_set, NULL::u64 AS p_ref_id, NULL::u32 AS p_first_period, NULL::u64 AS p_from_s, NULL::u64 AS p_until_s, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.org_project_finish_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_finish_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_finish'), public.audit_log_action_id('org_project_finish'));
BEGIN
  NEW.result := public.org_project_finish_apply(NEW.p_actor, NEW.p_org_id, NEW.p_project_id, NEW.p_member_id, NEW.p_ticket_id, NEW.p_origin, NEW.p_engine, NEW.p_db_id, NEW.p_ref_set, NEW.p_ref_id, NEW.p_first_period, NEW.p_from_s, NEW.p_until_s);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_finish_trigger INSTEAD OF INSERT ON public.org_project_finish_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_finish_trigger();
CREATE OR REPLACE FUNCTION public.org_project_finish(p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_ticket_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_ref_set u8, p_ref_id u64, p_first_period u32, p_from_s u64, p_until_s u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.org_project_finish_audit (p_actor, p_org_id, p_project_id, p_member_id, p_ticket_id, p_origin, p_engine, p_db_id, p_ref_set, p_ref_id, p_first_period, p_from_s, p_until_s) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING result;
$$;

-- org/org_project/get.sql
CREATE OR REPLACE FUNCTION org_project_get(p_project_id u64)
RETURNS TABLE(org_id u64, creator_uid u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT p.org_id, p.creator_uid, p.name
  FROM public.org_project AS p WHERE p.id = p_project_id;
$$;

-- org/org_project/granted.sql
-- @stream
CREATE OR REPLACE FUNCTION org_project_granted(p_member_id u64)
RETURNS TABLE(project_id u64, role u8)
LANGUAGE sql STABLE
AS $$
  SELECT m.project_id, m.role FROM public.org_project_member AS m
  WHERE m.member_id = p_member_id ORDER BY m.project_id ASC;
$$;

-- org/org_project/join_org.sql
CREATE OR REPLACE FUNCTION org_project_join_org_apply(p_actor u64, p_org_id u64, p_uid u64, p_role u8)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('uid:' || p_uid::TEXT, 0));
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_uid AS uid WHERE p_actor <> p_uid AND p_role >= 1::u8 AND p_role <= 3::u8
      AND EXISTS(SELECT 1 FROM public.iam_uid WHERE id = p_uid)
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
  )
  INSERT INTO public.org_member (org_id, uid, role)
  SELECT p_org_id, allowed.uid, p_role FROM allowed
  ON CONFLICT (org_id, uid) DO UPDATE SET role = EXCLUDED.role RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.org_project_join_org_apply(u64, u64, u64, u8) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_join_org_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_uid, NULL::u8 AS p_role, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.org_project_join_org_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_join_org_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_join_org'), public.audit_log_action_id('org_project_join_org'));
BEGIN
  NEW.result := public.org_project_join_org_apply(NEW.p_actor, NEW.p_org_id, NEW.p_uid, NEW.p_role);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, NEW.p_actor, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_join_org_trigger INSTEAD OF INSERT ON public.org_project_join_org_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_join_org_trigger();
CREATE OR REPLACE FUNCTION public.org_project_join_org(p_actor u64, p_org_id u64, p_uid u64, p_role u8) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.org_project_join_org_audit (p_actor, p_org_id, p_uid, p_role) VALUES ($1, $2, $3, $4) RETURNING result;
$$;

-- org/org_project/leave_org.sql
CREATE OR REPLACE FUNCTION org_project_leave_org_apply(p_actor u64, p_org_id u64, p_uid u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH r AS (
    DELETE FROM public.org_member WHERE org_id = p_org_id AND uid = p_uid AND p_actor <> p_uid
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;

REVOKE ALL ON FUNCTION public.org_project_leave_org_apply(u64, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_leave_org_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_uid, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.org_project_leave_org_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_leave_org_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_leave_org'), public.audit_log_action_id('org_project_leave_org'));
BEGIN
  NEW.result := public.org_project_leave_org_apply(NEW.p_actor, NEW.p_org_id, NEW.p_uid);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, NEW.p_actor, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_leave_org_trigger INSTEAD OF INSERT ON public.org_project_leave_org_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_leave_org_trigger();
CREATE OR REPLACE FUNCTION public.org_project_leave_org(p_actor u64, p_org_id u64, p_uid u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.org_project_leave_org_audit (p_actor, p_org_id, p_uid) VALUES ($1, $2, $3) RETURNING result;
$$;

-- org/org_project/li.sql
-- @stream
CREATE OR REPLACE FUNCTION org_project_li(p_org_id u64)
RETURNS TABLE(id u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT p.id, p.name
  FROM public.org_project AS p WHERE p.org_id = p_org_id ORDER BY p.id ASC;
$$;

-- org/org_project/member.sql
CREATE OR REPLACE FUNCTION org_project_member(p_org_id u64, p_uid u64)
RETURNS TABLE(id u64, role u8)
LANGUAGE sql STABLE
AS $$
  SELECT m.id, m.role FROM public.org_member AS m
  WHERE m.org_id = p_org_id AND m.uid = p_uid;
$$;

-- org/org_project/open.sql
-- One statement creates the payer, membership and default project. A different owner gets no row.
CREATE OR REPLACE FUNCTION org_project_open_apply(p_app TEXT, p_customer TEXT, p_uid u64, p_name TEXT)
RETURNS TABLE(org_id u64, project_id u64)
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('uid:' || p_uid::TEXT, 0));
  WITH verified AS (
    SELECT p_uid AS uid WHERE p_uid > 0::u64 AND p_name <> '' AND p_app <> '' AND p_customer <> ''
      AND EXISTS(SELECT 1 FROM public.iam_uid WHERE id = p_uid)
  ), payer AS (
    INSERT INTO public.org (app, customer, creator_uid, owner_uid, name)
    SELECT p_app, p_customer, verified.uid, verified.uid, p_name FROM verified
    ON CONFLICT (app, customer) DO UPDATE SET owner_uid = EXCLUDED.owner_uid
    WHERE public.org.owner_uid = EXCLUDED.owner_uid RETURNING id
  ), membership AS (
    INSERT INTO public.org_member (org_id, uid, role)
    SELECT payer.id, p_uid, 1::u8 FROM payer
    ON CONFLICT (org_id, uid) DO SELECT RETURNING org_id
  )
  INSERT INTO public.org_project (org_id, creator_uid, name)
  SELECT membership.org_id, p_uid, '' FROM membership
  ON CONFLICT (org_id, name) DO SELECT RETURNING org_id, id;
$$;

REVOKE ALL ON FUNCTION public.org_project_open_apply(TEXT, TEXT, u64, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_open_audit AS SELECT NULL::TEXT AS p_app, NULL::TEXT AS p_customer, NULL::u64 AS p_uid, NULL::TEXT AS p_name, NULL::u64 AS out_0, NULL::u64 AS out_1 WHERE false;
REVOKE ALL ON public.org_project_open_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_open_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_open'), public.audit_log_action_id('org_project_open'));
BEGIN
  SELECT * INTO NEW.out_0, NEW.out_1 FROM public.org_project_open_apply(NEW.p_app, NEW.p_customer, NEW.p_uid, NEW.p_name);
  IF NOT FOUND THEN RETURN NULL; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, 0::u64, 0::u64, NEW.out_0, NEW.out_1, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_open_trigger INSTEAD OF INSERT ON public.org_project_open_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_open_trigger();
CREATE OR REPLACE FUNCTION public.org_project_open(p_app TEXT, p_customer TEXT, p_uid u64, p_name TEXT) RETURNS TABLE(org_id u64, project_id u64)
LANGUAGE sql AS $$
  INSERT INTO public.org_project_open_audit (p_app, p_customer, p_uid, p_name) VALUES ($1, $2, $3, $4) RETURNING out_0, out_1;
$$;

-- org/org_project/org.sql
CREATE OR REPLACE FUNCTION org_project_org(p_org_id u64)
RETURNS TABLE(owner_uid u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT t.owner_uid, t.name
  FROM public.org AS t WHERE t.id = p_org_id;
$$;

-- org/org_project/pending.sql
-- @stream
CREATE OR REPLACE FUNCTION org_project_pending(p_actor u64, p_org_id u64, p_project_id u64)
RETURNS TABLE(request_id u64, id u64, member_id u64, origin u64, engine TEXT, name TEXT, ref_set u8, ref_id u64)
LANGUAGE sql STABLE AS $$
  SELECT t.request_id, t.id, t.member_id, t.origin, t.engine, t.name, t.ref_set, t.ref_id
  FROM public.org_db_request AS t
  WHERE t.project_id = p_project_id
    AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
    AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
    AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS b WHERE b.ticket_id = t.id)
  ORDER BY t.request_id ASC;
$$;

-- org/org_project/request.sql
CREATE OR REPLACE FUNCTION org_project_request_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_request_id u64,
  p_origin u64, p_engine TEXT, p_name TEXT, p_ref_set u8, p_ref_id u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_project_id AS project_id
    WHERE p_request_id > 0::u64 AND p_origin > 0::u64 AND p_name <> '' AND p_engine <> ''
      AND (p_ref_set = 1::u8 OR (p_ref_set = 0::u8 AND p_ref_id = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS m
        WHERE m.id = p_member_id AND m.org_id = p_org_id AND m.uid = p_actor AND (
          m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          OR EXISTS(SELECT 1 FROM public.org_project_member WHERE project_id = p_project_id
            AND member_id = p_member_id AND role = 3::u8)))
      AND NOT EXISTS(SELECT 1 FROM public.org_db_request WHERE project_id = p_project_id
        AND engine = p_engine AND name = p_name)
  )
  INSERT INTO public.org_db_request (project_id, request_id, member_id, origin, engine, name, ref_set, ref_id)
  SELECT allowed.project_id, p_request_id, p_member_id, p_origin, p_engine, p_name, p_ref_set, p_ref_id FROM allowed
  ON CONFLICT (project_id, request_id) DO NOTHING RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.org_project_request_apply(u64, u64, u64, u64, u64, u64, TEXT, TEXT, u8, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_request_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_project_id, NULL::u64 AS p_member_id, NULL::u64 AS p_request_id, NULL::u64 AS p_origin, NULL::TEXT AS p_engine, NULL::TEXT AS p_name, NULL::u8 AS p_ref_set, NULL::u64 AS p_ref_id, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.org_project_request_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_request_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_request'), public.audit_log_action_id('org_project_request'));
BEGIN
  NEW.result := public.org_project_request_apply(NEW.p_actor, NEW.p_org_id, NEW.p_project_id, NEW.p_member_id, NEW.p_request_id, NEW.p_origin, NEW.p_engine, NEW.p_name, NEW.p_ref_set, NEW.p_ref_id);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_request_trigger INSTEAD OF INSERT ON public.org_project_request_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_request_trigger();
CREATE OR REPLACE FUNCTION public.org_project_request(p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_request_id u64, p_origin u64, p_engine TEXT, p_name TEXT, p_ref_set u8, p_ref_id u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.org_project_request_audit (p_actor, p_org_id, p_project_id, p_member_id, p_request_id, p_origin, p_engine, p_name, p_ref_set, p_ref_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING result;
$$;

-- org/org_project/resolve.sql
CREATE OR REPLACE FUNCTION org_project_resolve(p_origin u64, p_engine TEXT, p_db_id u64)
RETURNS TABLE(project_id u64, binding_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT r.project_id, r.id FROM public.org_project_db AS r
  WHERE r.origin = p_origin AND r.engine = p_engine AND r.db_id = p_db_id;
$$;

-- org/org_project/revoke.sql
CREATE OR REPLACE FUNCTION org_project_revoke_apply(p_actor u64, p_uid u64, p_org_id u64, p_project_id u64, p_member_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH written AS (
    DELETE FROM public.org_project_member
    WHERE project_id = p_project_id AND member_id = p_member_id AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS target
        WHERE target.id = p_member_id AND target.uid = p_uid AND target.org_id = p_org_id
          AND (target.role = 1::u8 OR target.role = 2::u8))
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid <> p_uid)
      AND (EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
        OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
          AND (m.role = 3::u8 OR (EXISTS(SELECT 1 FROM public.org_project_member AS g
            WHERE g.project_id = p_project_id AND g.member_id = m.id AND g.role = 3::u8)
            AND NOT EXISTS(SELECT 1 FROM public.org_project_member AS prior
              WHERE prior.project_id = p_project_id AND prior.member_id = p_member_id AND prior.role = 3::u8)))))
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM written);
$$;

REVOKE ALL ON FUNCTION public.org_project_revoke_apply(u64, u64, u64, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_revoke_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_uid, NULL::u64 AS p_org_id, NULL::u64 AS p_project_id, NULL::u64 AS p_member_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.org_project_revoke_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_revoke_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_revoke'), public.audit_log_action_id('org_project_revoke'));
BEGIN
  NEW.result := public.org_project_revoke_apply(NEW.p_actor, NEW.p_uid, NEW.p_org_id, NEW.p_project_id, NEW.p_member_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, NEW.p_actor, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_revoke_trigger INSTEAD OF INSERT ON public.org_project_revoke_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_revoke_trigger();
CREATE OR REPLACE FUNCTION public.org_project_revoke(p_actor u64, p_uid u64, p_org_id u64, p_project_id u64, p_member_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.org_project_revoke_audit (p_actor, p_uid, p_org_id, p_project_id, p_member_id) VALUES ($1, $2, $3, $4, $5) RETURNING result;
$$;

-- org/org_project/role.sql
CREATE OR REPLACE FUNCTION org_project_role(p_project_id u64, p_member_id u64)
RETURNS u8
LANGUAGE sql STABLE
AS $$
  SELECT m.role FROM public.org_project_member AS m
  WHERE m.project_id = p_project_id AND m.member_id = p_member_id;
$$;

-- org/org_project/roster.sql
-- @stream
CREATE OR REPLACE FUNCTION org_project_roster(p_actor u64, p_org_id u64)
RETURNS TABLE(uid u64, member_id u64, role u8, name TEXT, owner_uid u64)
LANGUAGE sql STABLE
AS $$
  SELECT m.uid, m.id, m.role,
    COALESCE((SELECT u.name FROM public.iam_uid AS u WHERE u.id = m.uid), ''),
    COALESCE((SELECT o.owner_uid FROM public.org AS o WHERE o.id = p_org_id), 0::u64)
  FROM public.org_member AS m
  WHERE m.org_id = p_org_id AND (
    EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = p_org_id AND o.owner_uid = p_actor)
    OR EXISTS(SELECT 1 FROM public.org_member AS a WHERE a.org_id = p_org_id AND a.uid = p_actor AND a.role = 3::u8)
  )
  ORDER BY m.uid ASC;
$$;

-- org/org_project/set_cap.sql
CREATE OR REPLACE FUNCTION org_project_set_cap_apply(p_actor u64, p_project_id u64, p_cap_minor u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH changed AS (
    UPDATE public.org_project SET cap_minor = p_cap_minor WHERE id = p_project_id
      AND EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = org_project.org_id AND o.owner_uid = p_actor)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.org_project_set_cap_apply(u64, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_set_cap_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_project_id, NULL::u64 AS p_cap_minor, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.org_project_set_cap_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_set_cap_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_set_cap'), public.audit_log_action_id('org_project_set_cap'));
BEGIN
  NEW.result := public.org_project_set_cap_apply(NEW.p_actor, NEW.p_project_id, NEW.p_cap_minor);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, 0::u64, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_set_cap_trigger INSTEAD OF INSERT ON public.org_project_set_cap_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_set_cap_trigger();
CREATE OR REPLACE FUNCTION public.org_project_set_cap(p_actor u64, p_project_id u64, p_cap_minor u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.org_project_set_cap_audit (p_actor, p_project_id, p_cap_minor) VALUES ($1, $2, $3) RETURNING result;
$$;

-- org/org_project/set_role.sql
CREATE OR REPLACE FUNCTION org_project_set_role_apply(p_actor u64, p_uid u64, p_org_id u64, p_project_id u64, p_member_id u64, p_role u8)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_member_id AS member_id
    WHERE p_role >= 1::u8 AND p_role <= 3::u8 AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS target
        WHERE target.id = p_member_id AND target.uid = p_uid AND target.org_id = p_org_id
          AND (target.role = 1::u8 OR target.role = 2::u8))
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid <> p_uid)
      AND (EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
        OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
          AND (m.role = 3::u8 OR (p_role <> 3::u8 AND EXISTS(SELECT 1 FROM public.org_project_member AS g
            WHERE g.project_id = p_project_id AND g.member_id = m.id AND g.role = 3::u8)
            AND NOT EXISTS(SELECT 1 FROM public.org_project_member AS prior
              WHERE prior.project_id = p_project_id AND prior.member_id = p_member_id AND prior.role = 3::u8)))))
  ), written AS (
    INSERT INTO public.org_project_member (project_id, member_id, role)
    SELECT p_project_id, allowed.member_id, p_role FROM allowed
    ON CONFLICT (project_id, member_id) DO UPDATE SET role = EXCLUDED.role
    RETURNING id
  )
  SELECT EXISTS(SELECT 1 FROM written);
$$;

REVOKE ALL ON FUNCTION public.org_project_set_role_apply(u64, u64, u64, u64, u64, u8) FROM PUBLIC;
CREATE OR REPLACE VIEW public.org_project_set_role_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_uid, NULL::u64 AS p_org_id, NULL::u64 AS p_project_id, NULL::u64 AS p_member_id, NULL::u8 AS p_role, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.org_project_set_role_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.org_project_set_role_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'org_project_set_role'), public.audit_log_action_id('org_project_set_role'));
BEGIN
  NEW.result := public.org_project_set_role_apply(NEW.p_actor, NEW.p_uid, NEW.p_org_id, NEW.p_project_id, NEW.p_member_id, NEW.p_role);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_uid, NEW.p_actor, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER org_project_set_role_trigger INSTEAD OF INSERT ON public.org_project_set_role_audit
FOR EACH ROW EXECUTE FUNCTION public.org_project_set_role_trigger();
CREATE OR REPLACE FUNCTION public.org_project_set_role(p_actor u64, p_uid u64, p_org_id u64, p_project_id u64, p_member_id u64, p_role u8) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.org_project_set_role_audit (p_actor, p_uid, p_org_id, p_project_id, p_member_id, p_role) VALUES ($1, $2, $3, $4, $5, $6) RETURNING result;
$$;

-- org/org_project/ticket.sql
CREATE OR REPLACE FUNCTION org_project_ticket(
  p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_request_id u64
)
RETURNS TABLE(id u64, origin u64, engine TEXT, name TEXT, ref_set u8, ref_id u64, db_id u64, first_period u32)
LANGUAGE sql STABLE AS $$
  SELECT t.id, t.origin, t.engine, t.name, t.ref_set, t.ref_id,
    COALESCE((SELECT d.db_id FROM public.org_project_db AS d WHERE d.ticket_id = t.id), 0::u64),
    COALESCE((SELECT d.first_period FROM public.org_project_db AS d WHERE d.ticket_id = t.id), 0::u32)
  FROM public.org_db_request AS t
  WHERE t.project_id = p_project_id AND t.request_id = p_request_id AND (
        t.member_id = p_member_id OR (
          EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          AND EXISTS(SELECT 1 FROM public.org_project_db AS d WHERE d.ticket_id = t.id)))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS m
        WHERE m.id = p_member_id AND m.org_id = p_org_id AND m.uid = p_actor AND (
          m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          OR EXISTS(SELECT 1 FROM public.org_project_member WHERE project_id = p_project_id
            AND member_id = p_member_id AND role = 3::u8)));
$$;

-- bill/bill/access.sql
-- Project zero denotes the entire organization. Always resolve the current membership.
CREATE OR REPLACE FUNCTION bill_access(p_actor u64, p_org_id u64, p_project_id u64)
RETURNS bool
LANGUAGE sql STABLE
AS $$
  SELECT (p_project_id = 0::u64 OR EXISTS(
    SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id
  )) AND (
    EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
    OR EXISTS(
      SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
        AND (m.role >= 2::u8 OR (p_project_id > 0::u64 AND EXISTS(
          SELECT 1 FROM public.org_project_member WHERE project_id = p_project_id AND member_id = m.id
        )))
    )
  );
$$;

-- bill/bill/by_org.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_by_org(p_actor u64, p_period u32, p_org_id u64)
RETURNS TABLE(id u64, project_id u64, origin u64, engine TEXT, db_id u64, label TEXT, as_of_ms u64, cpu_us u128, live_byte u64, byte_day u128, share_cnt u64, ref_set u8, ref_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT b.id, b.project_id, b.origin, b.engine, b.db_id, b.label, b.as_of_ms, b.cpu_us, b.live_byte, b.byte_day, b.share_cnt, b.ref_set, b.ref_id
  FROM public.bill_usage AS b
  WHERE b.period = p_period AND b.org_id = p_org_id
    AND (
      EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = p_org_id AND o.owner_uid = p_actor)
      OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor AND m.role >= 2::u8)
    )
  ORDER BY b.id ASC;
$$;

-- bill/bill/by_project.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_by_project(p_actor u64, p_period u32, p_project_id u64, p_org_id u64)
RETURNS TABLE(id u64, project_id u64, origin u64, engine TEXT, db_id u64, label TEXT, as_of_ms u64, cpu_us u128, live_byte u64, byte_day u128, share_cnt u64, ref_set u8, ref_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT b.id, b.project_id, b.origin, b.engine, b.db_id, b.label, b.as_of_ms, b.cpu_us, b.live_byte, b.byte_day, b.share_cnt, b.ref_set, b.ref_id
  FROM public.bill_usage AS b
  WHERE b.period = p_period AND b.project_id = p_project_id AND b.org_id = p_org_id
    AND EXISTS(SELECT 1 FROM public.org_project AS p WHERE p.id = p_project_id AND p.org_id = p_org_id)
    AND (
      EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = p_org_id AND o.owner_uid = p_actor)
      OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor AND (m.role >= 2::u8 OR EXISTS(
        SELECT 1 FROM public.org_project_member AS g WHERE g.project_id = p_project_id AND g.member_id = m.id
      )))
    )
  ORDER BY b.id ASC;
$$;

-- bill/bill/close.sql
-- Check the resource high-water mark again under the same lock as bill_record.
CREATE OR REPLACE FUNCTION bill_close_apply(
  p_org_id u64, p_period u32, p_policy_id u64, p_end_ms u64, p_last_id u64, p_binding_id u64,
  p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_amount_minor u128, p_source_ref TEXT
)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_org_id AS org_id WHERE p_source_ref <> '' AND p_end_ms > 0::u64
      AND EXISTS(SELECT 1 FROM public.bill_policy WHERE id = p_policy_id AND org_id = p_org_id AND period = p_period
        AND (free = 0::u8 OR p_amount_minor = 0::u128))
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE period = p_period AND org_id = p_org_id AND id > p_last_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
        WHERE d.org_id = p_org_id AND d.id > p_binding_id AND d.first_period <= p_period)
  )
  INSERT INTO public.bill_statement (org_id, period, policy_id, end_ms, last_id, cpu_us, live_byte, byte_day, amount_minor, source_ref)
  SELECT valid.org_id, p_period, p_policy_id, p_end_ms, p_last_id, p_cpu_us, p_live_byte, p_byte_day, p_amount_minor, p_source_ref FROM valid
  ON CONFLICT (org_id, period) DO UPDATE SET last_id = EXCLUDED.last_id
  WHERE public.bill_statement.source_ref = EXCLUDED.source_ref AND public.bill_statement.policy_id = EXCLUDED.policy_id
    AND public.bill_statement.end_ms = EXCLUDED.end_ms AND public.bill_statement.last_id = EXCLUDED.last_id
    AND public.bill_statement.cpu_us = EXCLUDED.cpu_us AND public.bill_statement.live_byte = EXCLUDED.live_byte
    AND public.bill_statement.byte_day = EXCLUDED.byte_day AND public.bill_statement.amount_minor = EXCLUDED.amount_minor
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_close_apply(u64, u32, u64, u64, u64, u64, u128, u64, u128, u128, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_close_audit AS SELECT NULL::u64 AS p_org_id, NULL::u32 AS p_period, NULL::u64 AS p_policy_id, NULL::u64 AS p_end_ms, NULL::u64 AS p_last_id, NULL::u64 AS p_binding_id, NULL::u128 AS p_cpu_us, NULL::u64 AS p_live_byte, NULL::u128 AS p_byte_day, NULL::u128 AS p_amount_minor, NULL::TEXT AS p_source_ref, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_close_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_close_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_close'), public.audit_log_action_id('bill_close'));
BEGIN
  NEW.result := public.bill_close_apply(NEW.p_org_id, NEW.p_period, NEW.p_policy_id, NEW.p_end_ms, NEW.p_last_id, NEW.p_binding_id, NEW.p_cpu_us, NEW.p_live_byte, NEW.p_byte_day, NEW.p_amount_minor, NEW.p_source_ref);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_close_trigger INSTEAD OF INSERT ON public.bill_close_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_close_trigger();
CREATE OR REPLACE FUNCTION public.bill_close(p_org_id u64, p_period u32, p_policy_id u64, p_end_ms u64, p_last_id u64, p_binding_id u64, p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_amount_minor u128, p_source_ref TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_close_audit (p_org_id, p_period, p_policy_id, p_end_ms, p_last_id, p_binding_id, p_cpu_us, p_live_byte, p_byte_day, p_amount_minor, p_source_ref) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING result;
$$;

-- bill/bill/current.sql
-- Read the last reconciled total for the drill-down. Zero time means pending.
CREATE OR REPLACE FUNCTION bill_current(p_org_id u64, p_period u32)
RETURNS TABLE(as_of_ms u64, amount_minor u128, last_id u64)
LANGUAGE sql STABLE AS $$
  SELECT COALESCE((SELECT s.end_ms FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period), p.as_of_ms),
    COALESCE((SELECT s.amount_minor FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period), p.estimated_minor),
    COALESCE((SELECT s.last_id FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period), p.last_id)
  FROM public.bill_policy AS p WHERE p.org_id = p_org_id AND p.period = p_period
    AND (EXISTS(SELECT 1 FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period)
      OR (NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
          WHERE d.org_id = p_org_id AND d.id > p.binding_id AND d.first_period <= p_period)
        AND NOT EXISTS(SELECT 1 FROM public.bill_usage AS b
          WHERE b.org_id = p_org_id AND b.period = p_period AND b.id > p.last_id)));
$$;

-- bill/bill/estimate.sql
-- Cache only reconciled totals. Published statements take precedence.
CREATE OR REPLACE FUNCTION bill_estimate_apply(p_org_id u64, p_period u32, p_as_of_ms u64, p_amount_minor u128, p_last_id u64, p_binding_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_policy SET as_of_ms = p_as_of_ms, estimated_minor = p_amount_minor, last_id = p_last_id, binding_id = p_binding_id
    WHERE org_id = p_org_id AND period = p_period AND as_of_ms <= p_as_of_ms
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE period = p_period AND org_id = p_org_id AND id > p_last_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
        WHERE d.org_id = p_org_id AND d.id > p_binding_id AND d.first_period <= p_period)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.bill_estimate_apply(u64, u32, u64, u128, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_estimate_audit AS SELECT NULL::u64 AS p_org_id, NULL::u32 AS p_period, NULL::u64 AS p_as_of_ms, NULL::u128 AS p_amount_minor, NULL::u64 AS p_last_id, NULL::u64 AS p_binding_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.bill_estimate_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_estimate_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_estimate'), public.audit_log_action_id('bill_estimate'));
BEGIN
  NEW.result := public.bill_estimate_apply(NEW.p_org_id, NEW.p_period, NEW.p_as_of_ms, NEW.p_amount_minor, NEW.p_last_id, NEW.p_binding_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_estimate_trigger INSTEAD OF INSERT ON public.bill_estimate_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_estimate_trigger();
CREATE OR REPLACE FUNCTION public.bill_estimate(p_org_id u64, p_period u32, p_as_of_ms u64, p_amount_minor u128, p_last_id u64, p_binding_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.bill_estimate_audit (p_org_id, p_period, p_as_of_ms, p_amount_minor, p_last_id, p_binding_id) VALUES ($1, $2, $3, $4, $5, $6) RETURNING result;
$$;

-- bill/bill/export.sql
-- Read a single provisioned resource at a published watermark. Do not expose seller prices or logins.
CREATE OR REPLACE FUNCTION bill_export(
  p_actor u64, p_org_id u64, p_project_id u64, p_ref_id u64, p_period u32, p_origin u64, p_engine TEXT, p_db_id u64
)
RETURNS TABLE(label TEXT, as_of_ms u64, cpu_us u128, live_byte u64, byte_day u128)
LANGUAGE sql STABLE AS $$
  SELECT b.label, b.as_of_ms, b.cpu_us, b.live_byte, b.byte_day
  FROM public.bill_usage AS b
  WHERE b.period = p_period AND b.origin = p_origin AND b.engine = p_engine AND b.db_id = p_db_id
    AND b.org_id = p_org_id AND b.project_id = p_project_id AND b.ref_set = 1::u8 AND b.ref_id = p_ref_id
    AND (EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
        AND (m.role >= 2::u8 OR EXISTS(SELECT 1 FROM public.org_project_member
          WHERE project_id = p_project_id AND member_id = m.id))))
    AND b.id <= COALESCE(
      (SELECT s.last_id FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period),
      (SELECT p.last_id FROM public.bill_policy AS p WHERE p.org_id = p_org_id AND p.period = p_period))
    AND b.as_of_ms > 0::u64 AND b.as_of_ms = COALESCE(
      (SELECT s.end_ms FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period),
      (SELECT p.as_of_ms FROM public.bill_policy AS p WHERE p.org_id = p_org_id AND p.period = p_period
        AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
          WHERE d.org_id = p_org_id AND d.id > p.binding_id AND d.first_period <= p_period)
        AND NOT EXISTS(SELECT 1 FROM public.bill_usage AS u
          WHERE u.org_id = p_org_id AND u.period = p_period AND u.id > p.last_id)));
$$;

-- bill/bill/get.sql
CREATE OR REPLACE FUNCTION bill_get(p_period u32, p_origin u64, p_engine TEXT, p_db_id u64)
RETURNS TABLE(project_id u64, org_id u64, label TEXT, as_of_ms u64, cpu_us u128, live_byte u64, byte_day u128, share_cnt u64, id u64)
LANGUAGE sql STABLE
AS $$
  SELECT b.project_id, b.org_id, b.label, b.as_of_ms, b.cpu_us, b.live_byte, b.byte_day, b.share_cnt, b.id
  FROM public.bill_usage AS b
  WHERE b.period = p_period AND b.origin = p_origin AND b.engine = p_engine AND b.db_id = p_db_id;
$$;

-- bill/bill/history.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_history(p_actor u64, p_org_id u64)
RETURNS TABLE(period u32, id u64, currency TEXT, minor_digits u8, amount_minor u128, end_ms u64, cpu_us u128, live_byte u64, byte_day u128)
LANGUAGE sql STABLE
AS $$
  SELECT s.period, s.id,
    COALESCE((SELECT f.code FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.id = s.policy_id), ''),
    COALESCE((SELECT f.minor_digits FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.id = s.policy_id), 0::u8),
    s.amount_minor, s.end_ms, s.cpu_us, s.live_byte, s.byte_day
  FROM public.bill_statement AS s
  WHERE s.org_id = p_org_id AND (
    EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = p_org_id AND o.owner_uid = p_actor)
    OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor AND m.role >= 2::u8)
  )
  ORDER BY s.period DESC;
$$;

-- bill/bill/inventory.sql
-- Only trusted background workers may read an entire payer's inventory.
-- @stream
CREATE OR REPLACE FUNCTION bill_inventory(p_org_id u64, p_period u32)
RETURNS TABLE(id u64, origin u64, engine TEXT, db_id u64, first_period u32, name TEXT)
LANGUAGE sql STABLE AS $$
  SELECT d.id, d.origin, d.engine, d.db_id, d.first_period,
    COALESCE((SELECT t.name FROM public.org_db_request AS t WHERE t.id = d.ticket_id), '')
  FROM public.org_project_db AS d
  WHERE d.org_id = p_org_id AND d.first_period <= p_period
  ORDER BY d.id ASC;
$$;

-- bill/bill/loss_get.sql
-- Only a valid, visible pair defaults to zero. A missing or unauthorized scope returns no row.
CREATE OR REPLACE FUNCTION bill_loss_get(p_actor u64, p_org_id u64, p_channel_id u64, p_paid_code TEXT)
RETURNS TABLE(loss_ppm u32)
LANGUAGE sql STABLE
AS $$
  SELECT COALESCE((SELECT l.loss_ppm FROM public.bill_loss AS l
    WHERE l.org_id = p_org_id AND l.channel_id = p_channel_id AND l.paid_code = p_paid_code), 0::u32)
  FROM public.org AS o
  WHERE o.id = p_org_id AND p_channel_id > 0::u64
    AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_paid_code AND enabled = 1::u8)
    AND (o.owner_uid = p_actor
      OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role = 2::u8));
$$;

-- bill/bill/loss_li.sql
-- @bounded
CREATE OR REPLACE FUNCTION bill_loss_li(p_actor u64, p_org_id u64, p_channel_id u64)
RETURNS TABLE(paid_code TEXT, minor_digits u8, loss_ppm u32)
LANGUAGE sql STABLE
AS $$
  SELECT c.code, c.minor_digits, COALESCE((SELECT l.loss_ppm FROM public.bill_loss AS l
    WHERE l.org_id = p_org_id AND l.channel_id = p_channel_id AND l.paid_code = c.code), 0::u32)
  FROM public.org AS o, public.bill_channel AS ch, public.bill_channel_currency AS p, public.fx_currency AS c
  WHERE o.id = p_org_id AND (o.owner_uid = p_actor OR EXISTS(
      SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role = 2::u8))
    AND ch.id = p_channel_id AND ch.enabled = 1::u8
    AND p.channel_id = ch.id AND p.enabled = 1::u8 AND c.code = p.paid_code AND c.enabled = 1::u8
  ORDER BY p.id ASC;
$$;

-- bill/bill/loss_set.sql
-- An explicit zero resets this pair to the default.
CREATE OR REPLACE FUNCTION bill_loss_set_apply(p_actor u64, p_org_id u64, p_channel_id u64, p_paid_code TEXT, p_loss_ppm u32)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_org_id AS org_id
    WHERE p_channel_id > 0::u64 AND p_loss_ppm < 1000000::u32
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_paid_code AND enabled = 1::u8)
  )
  INSERT INTO public.bill_loss (org_id, channel_id, paid_code, loss_ppm)
  SELECT allowed.org_id, p_channel_id, p_paid_code, p_loss_ppm FROM allowed
  ON CONFLICT (org_id, channel_id, paid_code) DO UPDATE SET loss_ppm = EXCLUDED.loss_ppm
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_loss_set_apply(u64, u64, u64, TEXT, u32) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_loss_set_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_channel_id, NULL::TEXT AS p_paid_code, NULL::u32 AS p_loss_ppm, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_loss_set_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_loss_set_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_loss_set'), public.audit_log_action_id('bill_loss_set'));
BEGIN
  NEW.result := public.bill_loss_set_apply(NEW.p_actor, NEW.p_org_id, NEW.p_channel_id, NEW.p_paid_code, NEW.p_loss_ppm);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_loss_set_trigger INSTEAD OF INSERT ON public.bill_loss_set_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_loss_set_trigger();
CREATE OR REPLACE FUNCTION public.bill_loss_set(p_actor u64, p_org_id u64, p_channel_id u64, p_paid_code TEXT, p_loss_ppm u32) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_loss_set_audit (p_actor, p_org_id, p_channel_id, p_paid_code, p_loss_ppm) VALUES ($1, $2, $3, $4, $5) RETURNING result;
$$;

-- bill/bill/meter_page.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_meter_page(p_period u32, p_org_id u64)
RETURNS TABLE(id u64, project_id u64, origin u64, engine TEXT, db_id u64, label TEXT, as_of_ms u64, cpu_us u128, live_byte u64, byte_day u128, share_cnt u64, ref_set u8, ref_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT b.id, b.project_id, b.origin, b.engine, b.db_id, b.label, b.as_of_ms, b.cpu_us, b.live_byte, b.byte_day, b.share_cnt, b.ref_set, b.ref_id
  FROM public.bill_usage AS b
  WHERE b.period = p_period AND b.org_id = p_org_id
  ORDER BY b.id ASC;
$$;

-- bill/bill/policy_get.sql
CREATE OR REPLACE FUNCTION bill_policy_get(p_org_id u64, p_period u32)
RETURNS TABLE(id u64, currency TEXT, free u8, free_cpu_us u128, free_byte u64, cpu_million_ms_minor u64, gb_month_minor u64, limited u8, cap_minor u64)
LANGUAGE sql STABLE
AS $$
  SELECT p.id, f.code, p.free, p.free_cpu_us, p.free_byte, p.cpu_million_ms_minor, p.gb_month_minor, p.limited, p.cap_minor
  FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.org_id = p_org_id AND p.period = p_period;
$$;

-- bill/bill/policy_limit.sql
CREATE OR REPLACE FUNCTION bill_policy_limit_apply(p_actor u64, p_org_id u64, p_period u32, p_limited u8, p_cap_minor u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_policy SET limited = p_limited, cap_minor = p_cap_minor
    WHERE org_id = p_org_id AND period = p_period AND free = 0::u8
      AND (p_limited = 1::u8 OR (p_limited = 0::u8 AND p_cap_minor = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.bill_policy_limit_apply(u64, u64, u32, u8, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_policy_limit_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u32 AS p_period, NULL::u8 AS p_limited, NULL::u64 AS p_cap_minor, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.bill_policy_limit_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_policy_limit_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_policy_limit'), public.audit_log_action_id('bill_policy_limit'));
BEGIN
  NEW.result := public.bill_policy_limit_apply(NEW.p_actor, NEW.p_org_id, NEW.p_period, NEW.p_limited, NEW.p_cap_minor);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_policy_limit_trigger INSTEAD OF INSERT ON public.bill_policy_limit_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_policy_limit_trigger();
CREATE OR REPLACE FUNCTION public.bill_policy_limit(p_actor u64, p_org_id u64, p_period u32, p_limited u8, p_cap_minor u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.bill_policy_limit_audit (p_actor, p_org_id, p_period, p_limited, p_cap_minor) VALUES ($1, $2, $3, $4, $5) RETURNING result;
$$;

-- bill/bill/policy_open.sql
-- Seller-only provisioning, never overwrite the rates of an open month.
CREATE OR REPLACE FUNCTION bill_policy_open_apply(
  p_org_id u64, p_period u32, p_currency TEXT, p_free u8, p_free_cpu_us u128, p_free_byte u64,
  p_cpu_million_ms_minor u64, p_gb_month_minor u64
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_org_id AS org_id, (SELECT c.id FROM public.fx_currency AS c WHERE c.code = p_currency) AS currency_id WHERE EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_currency AND enabled = 1::u8)
      AND ((p_free = 1::u8 AND p_cpu_million_ms_minor = 0::u64 AND p_gb_month_minor = 0::u64)
        OR (p_free = 0::u8 AND p_free_cpu_us = 0::u128 AND p_free_byte = 0::u64))
  )
  INSERT INTO public.bill_policy (org_id, period, currency_id, free, free_cpu_us, free_byte, cpu_million_ms_minor, gb_month_minor)
  SELECT valid.org_id, p_period, valid.currency_id, p_free, p_free_cpu_us, p_free_byte, p_cpu_million_ms_minor, p_gb_month_minor FROM valid
  ON CONFLICT (org_id, period) DO UPDATE SET free = EXCLUDED.free
  WHERE public.bill_policy.free = EXCLUDED.free AND public.bill_policy.currency_id = EXCLUDED.currency_id
    AND public.bill_policy.free_cpu_us = EXCLUDED.free_cpu_us AND public.bill_policy.free_byte = EXCLUDED.free_byte
    AND public.bill_policy.cpu_million_ms_minor = EXCLUDED.cpu_million_ms_minor AND public.bill_policy.gb_month_minor = EXCLUDED.gb_month_minor
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_policy_open_apply(u64, u32, TEXT, u8, u128, u64, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_policy_open_audit AS SELECT NULL::u64 AS p_org_id, NULL::u32 AS p_period, NULL::TEXT AS p_currency, NULL::u8 AS p_free, NULL::u128 AS p_free_cpu_us, NULL::u64 AS p_free_byte, NULL::u64 AS p_cpu_million_ms_minor, NULL::u64 AS p_gb_month_minor, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_policy_open_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_policy_open_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_policy_open'), public.audit_log_action_id('bill_policy_open'));
BEGIN
  NEW.result := public.bill_policy_open_apply(NEW.p_org_id, NEW.p_period, NEW.p_currency, NEW.p_free, NEW.p_free_cpu_us, NEW.p_free_byte, NEW.p_cpu_million_ms_minor, NEW.p_gb_month_minor);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_policy_open_trigger INSTEAD OF INSERT ON public.bill_policy_open_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_policy_open_trigger();
CREATE OR REPLACE FUNCTION public.bill_policy_open(p_org_id u64, p_period u32, p_currency TEXT, p_free u8, p_free_cpu_us u128, p_free_byte u64, p_cpu_million_ms_minor u64, p_gb_month_minor u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_policy_open_audit (p_org_id, p_period, p_currency, p_free, p_free_cpu_us, p_free_byte, p_cpu_million_ms_minor, p_gb_month_minor) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING result;
$$;

-- bill/bill/price_add.sql
CREATE OR REPLACE FUNCTION bill_price_add_apply(p_org_id u64, p_period u32, p_policy_id u64, p_product TEXT, p_cpu_million_ms_minor u64, p_gb_month_minor u64)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_policy_id AS policy_id WHERE p_product <> ''
      AND EXISTS(SELECT 1 FROM public.bill_policy WHERE id = p_policy_id AND org_id = p_org_id AND period = p_period AND free = 0::u8)
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE org_id = p_org_id AND period = p_period)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_price (policy_id, category, product, cpu_million_ms_minor, gb_month_minor)
  SELECT valid.policy_id, 1::u8, p_product, p_cpu_million_ms_minor, p_gb_month_minor FROM valid
  ON CONFLICT (policy_id, category, product) DO UPDATE SET product = EXCLUDED.product
  WHERE public.bill_price.cpu_million_ms_minor = EXCLUDED.cpu_million_ms_minor AND public.bill_price.gb_month_minor = EXCLUDED.gb_month_minor
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_price_add_apply(u64, u32, u64, TEXT, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_price_add_audit AS SELECT NULL::u64 AS p_org_id, NULL::u32 AS p_period, NULL::u64 AS p_policy_id, NULL::TEXT AS p_product, NULL::u64 AS p_cpu_million_ms_minor, NULL::u64 AS p_gb_month_minor, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_price_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_price_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_price_add'), public.audit_log_action_id('bill_price_add'));
BEGIN
  NEW.result := public.bill_price_add_apply(NEW.p_org_id, NEW.p_period, NEW.p_policy_id, NEW.p_product, NEW.p_cpu_million_ms_minor, NEW.p_gb_month_minor);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_price_add_trigger INSTEAD OF INSERT ON public.bill_price_add_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_price_add_trigger();
CREATE OR REPLACE FUNCTION public.bill_price_add(p_org_id u64, p_period u32, p_policy_id u64, p_product TEXT, p_cpu_million_ms_minor u64, p_gb_month_minor u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_price_add_audit (p_org_id, p_period, p_policy_id, p_product, p_cpu_million_ms_minor, p_gb_month_minor) VALUES ($1, $2, $3, $4, $5, $6) RETURNING result;
$$;

-- bill/bill/price_get.sql
CREATE OR REPLACE FUNCTION bill_price_get(p_policy_id u64, p_category u8, p_product TEXT)
RETURNS TABLE(cpu_million_ms_minor u64, gb_month_minor u64)
LANGUAGE sql STABLE AS $$
  SELECT p.cpu_million_ms_minor, p.gb_month_minor FROM public.bill_price AS p
  WHERE p.policy_id = p_policy_id AND p.category = p_category AND p.product = p_product;
$$;

-- bill/bill/receipt_add.sql
-- payment_ref is the site-unique merchant and transaction reference, never the webhook event ID.
-- Validate currency identity even for delayed confirmations after a currency was disabled.
CREATE OR REPLACE FUNCTION bill_receipt_add_apply(
  p_org_id u64, p_paid_ms u64, p_book_code TEXT, p_book_atom u128,
  p_base_code TEXT, p_base_atom u128, p_paid_code TEXT, p_paid_minor u128,
  p_channel_id u64, p_loss_ppm u32, p_loss_minor u128,
  p_quote_ref TEXT, p_payment_ref TEXT
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH verified AS (
    SELECT p_org_id AS org_id
    WHERE p_channel_id > 0::u64 AND p_loss_ppm < 1000000::u32 AND p_loss_minor < p_paid_minor
      AND (p_loss_ppm > 0::u32 OR p_loss_minor = 0::u128)
      AND p_paid_ms > 0::u64 AND p_book_atom > 0::u128 AND p_base_atom > 0::u128
      AND p_paid_minor > 0::u128 AND p_quote_ref <> '' AND p_payment_ref <> ''
      AND (p_book_code <> p_base_code OR p_book_atom = p_base_atom)
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_book_code)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_base_code)
      AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code)
  )
  INSERT INTO public.bill_receipt (org_id, paid_ms, book_code, book_atom, base_code, base_atom,
    paid_code, paid_minor, channel_id, loss_ppm, loss_minor, quote_ref, payment_ref)
  SELECT verified.org_id, p_paid_ms, p_book_code, p_book_atom, p_base_code, p_base_atom,
    p_paid_code, p_paid_minor, p_channel_id, p_loss_ppm, p_loss_minor, p_quote_ref, p_payment_ref FROM verified
  ON CONFLICT (payment_ref) DO UPDATE SET paid_ms = EXCLUDED.paid_ms
  WHERE public.bill_receipt.org_id = EXCLUDED.org_id
    AND public.bill_receipt.paid_ms = EXCLUDED.paid_ms
    AND public.bill_receipt.book_code = EXCLUDED.book_code
    AND public.bill_receipt.book_atom = EXCLUDED.book_atom
    AND public.bill_receipt.base_code = EXCLUDED.base_code
    AND public.bill_receipt.base_atom = EXCLUDED.base_atom
    AND public.bill_receipt.paid_code = EXCLUDED.paid_code
    AND public.bill_receipt.paid_minor = EXCLUDED.paid_minor
    AND public.bill_receipt.channel_id = EXCLUDED.channel_id
    AND public.bill_receipt.loss_ppm = EXCLUDED.loss_ppm
    AND public.bill_receipt.loss_minor = EXCLUDED.loss_minor
    AND public.bill_receipt.quote_ref = EXCLUDED.quote_ref
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_receipt_add_apply(u64, u64, TEXT, u128, TEXT, u128, TEXT, u128, u64, u32, u128, TEXT, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_receipt_add_audit AS SELECT NULL::u64 AS p_org_id, NULL::u64 AS p_paid_ms, NULL::TEXT AS p_book_code, NULL::u128 AS p_book_atom, NULL::TEXT AS p_base_code, NULL::u128 AS p_base_atom, NULL::TEXT AS p_paid_code, NULL::u128 AS p_paid_minor, NULL::u64 AS p_channel_id, NULL::u32 AS p_loss_ppm, NULL::u128 AS p_loss_minor, NULL::TEXT AS p_quote_ref, NULL::TEXT AS p_payment_ref, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_receipt_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_receipt_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_receipt_add'), public.audit_log_action_id('bill_receipt_add'));
BEGIN
  NEW.result := public.bill_receipt_add_apply(NEW.p_org_id, NEW.p_paid_ms, NEW.p_book_code, NEW.p_book_atom, NEW.p_base_code, NEW.p_base_atom, NEW.p_paid_code, NEW.p_paid_minor, NEW.p_channel_id, NEW.p_loss_ppm, NEW.p_loss_minor, NEW.p_quote_ref, NEW.p_payment_ref);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_receipt_add_trigger INSTEAD OF INSERT ON public.bill_receipt_add_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_receipt_add_trigger();
CREATE OR REPLACE FUNCTION public.bill_receipt_add(p_org_id u64, p_paid_ms u64, p_book_code TEXT, p_book_atom u128, p_base_code TEXT, p_base_atom u128, p_paid_code TEXT, p_paid_minor u128, p_channel_id u64, p_loss_ppm u32, p_loss_minor u128, p_quote_ref TEXT, p_payment_ref TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_receipt_add_audit (p_org_id, p_paid_ms, p_book_code, p_book_atom, p_base_code, p_base_atom, p_paid_code, p_paid_minor, p_channel_id, p_loss_ppm, p_loss_minor, p_quote_ref, p_payment_ref) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING result;
$$;

-- bill/bill/receipt_li.sql
-- Only the owner and billing readers can inspect the payer's receipt history.
CREATE OR REPLACE FUNCTION bill_receipt_li(p_actor u64, p_org_id u64, p_before_id u64)
RETURNS TABLE(id u64, paid_ms u64, book_code TEXT, book_atom u128, base_code TEXT,
  base_atom u128, paid_code TEXT, paid_minor u128, quote_ref TEXT, channel_id u64, loss_ppm u32, loss_minor u128)
LANGUAGE sql STABLE
AS $$
  SELECT r.id, r.paid_ms, r.book_code, r.book_atom, r.base_code, r.base_atom,
    r.paid_code, r.paid_minor, r.quote_ref, r.channel_id, r.loss_ppm, r.loss_minor
  FROM public.org AS o, public.bill_receipt AS r
  WHERE o.id = p_org_id AND r.org_id = o.id AND r.id < p_before_id AND (
    o.owner_uid = p_actor
    OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role = 2::u8)
  )
  ORDER BY r.id DESC LIMIT 50;
$$;

-- bill/bill/record.sql
-- The first snapshot pins the owner. A stale retry cannot reassign the database.
CREATE OR REPLACE FUNCTION bill_record_apply(
  p_period u32, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_org_id u64,
  p_label TEXT, p_as_of_ms u64, p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_share_cnt u64, p_binding_id u64
)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_project_id AS project_id,
      COALESCE((SELECT r.ref_set FROM public.bill_project_ref AS r WHERE r.binding_id = p_binding_id AND r.period <= p_period
        ORDER BY r.period DESC LIMIT 1), (SELECT d.ref_set FROM public.org_project_db AS d WHERE d.id = p_binding_id)) AS ref_set,
      COALESCE((SELECT r.ref_id FROM public.bill_project_ref AS r WHERE r.binding_id = p_binding_id AND r.period <= p_period
        ORDER BY r.period DESC LIMIT 1), (SELECT d.ref_id FROM public.org_project_db AS d WHERE d.id = p_binding_id)) AS ref_id
    WHERE EXISTS(SELECT 1 FROM public.org_project_db AS d WHERE d.id = p_binding_id
        AND d.org_id = p_org_id AND d.first_period <= p_period AND d.origin = p_origin AND d.engine = p_engine AND d.db_id = p_db_id AND d.project_id = p_project_id)
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_usage (period, project_id, origin, engine, db_id, org_id, label, as_of_ms, cpu_us, live_byte, byte_day, share_cnt, ref_set, ref_id)
  SELECT p_period, valid.project_id, p_origin, p_engine, p_db_id, p_org_id, p_label, p_as_of_ms, p_cpu_us, p_live_byte, p_byte_day, p_share_cnt, valid.ref_set, valid.ref_id FROM valid
  ON CONFLICT (period, origin, engine, db_id) DO UPDATE
  SET label = EXCLUDED.label, as_of_ms = EXCLUDED.as_of_ms, cpu_us = EXCLUDED.cpu_us,
      live_byte = EXCLUDED.live_byte, byte_day = EXCLUDED.byte_day, share_cnt = EXCLUDED.share_cnt
  WHERE public.bill_usage.project_id = EXCLUDED.project_id AND public.bill_usage.org_id = EXCLUDED.org_id
    AND (public.bill_usage.share_cnt = 0::u64 OR EXCLUDED.share_cnt > 0::u64)
    AND public.bill_usage.as_of_ms < EXCLUDED.as_of_ms
    AND public.bill_usage.cpu_us <= EXCLUDED.cpu_us AND public.bill_usage.byte_day <= EXCLUDED.byte_day
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_record_apply(u32, u64, u64, TEXT, u64, u64, TEXT, u64, u128, u64, u128, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_record_audit AS SELECT NULL::u32 AS p_period, NULL::u64 AS p_project_id, NULL::u64 AS p_origin, NULL::TEXT AS p_engine, NULL::u64 AS p_db_id, NULL::u64 AS p_org_id, NULL::TEXT AS p_label, NULL::u64 AS p_as_of_ms, NULL::u128 AS p_cpu_us, NULL::u64 AS p_live_byte, NULL::u128 AS p_byte_day, NULL::u64 AS p_share_cnt, NULL::u64 AS p_binding_id, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_record_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_record_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_record'), public.audit_log_action_id('bill_record'));
BEGIN
  NEW.result := public.bill_record_apply(NEW.p_period, NEW.p_project_id, NEW.p_origin, NEW.p_engine, NEW.p_db_id, NEW.p_org_id, NEW.p_label, NEW.p_as_of_ms, NEW.p_cpu_us, NEW.p_live_byte, NEW.p_byte_day, NEW.p_share_cnt, NEW.p_binding_id);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_record_trigger INSTEAD OF INSERT ON public.bill_record_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_record_trigger();
CREATE OR REPLACE FUNCTION public.bill_record(p_period u32, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_org_id u64, p_label TEXT, p_as_of_ms u64, p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_share_cnt u64, p_binding_id u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_record_audit (p_period, p_project_id, p_origin, p_engine, p_db_id, p_org_id, p_label, p_as_of_ms, p_cpu_us, p_live_byte, p_byte_day, p_share_cnt, p_binding_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING result;
$$;

-- bill/bill/schedule.sql
-- Only the trusted backend computes the next UTC period.
CREATE OR REPLACE FUNCTION bill_schedule_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64,
  p_ref_set u8, p_ref_id u64, p_period u32, p_binding_id u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_binding_id AS binding_id
    WHERE p_engine <> '' AND (p_ref_set = 1::u8 OR (p_ref_set = 0::u8 AND p_ref_id = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND (EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
        OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
          AND (m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org_project_member
            WHERE project_id = p_project_id AND member_id = m.id AND role = 3::u8))))
      AND EXISTS(SELECT 1 FROM public.org_project_db AS d WHERE d.id = p_binding_id
        AND d.origin = p_origin AND d.engine = p_engine AND d.db_id = p_db_id AND d.project_id = p_project_id)
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE period = p_period AND origin = p_origin AND engine = p_engine AND db_id = p_db_id)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_project_ref (binding_id, period, ref_set, ref_id)
  SELECT allowed.binding_id, p_period, p_ref_set, p_ref_id FROM allowed
  ON CONFLICT (binding_id, period) DO UPDATE SET ref_set = EXCLUDED.ref_set, ref_id = EXCLUDED.ref_id
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_schedule_apply(u64, u64, u64, u64, TEXT, u64, u8, u64, u32, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_schedule_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_project_id, NULL::u64 AS p_origin, NULL::TEXT AS p_engine, NULL::u64 AS p_db_id, NULL::u8 AS p_ref_set, NULL::u64 AS p_ref_id, NULL::u32 AS p_period, NULL::u64 AS p_binding_id, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_schedule_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_schedule_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_schedule'), public.audit_log_action_id('bill_schedule'));
BEGIN
  NEW.result := public.bill_schedule_apply(NEW.p_actor, NEW.p_org_id, NEW.p_project_id, NEW.p_origin, NEW.p_engine, NEW.p_db_id, NEW.p_ref_set, NEW.p_ref_id, NEW.p_period, NEW.p_binding_id);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, NEW.p_project_id, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_schedule_trigger INSTEAD OF INSERT ON public.bill_schedule_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_schedule_trigger();
CREATE OR REPLACE FUNCTION public.bill_schedule(p_actor u64, p_org_id u64, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_ref_set u8, p_ref_id u64, p_period u32, p_binding_id u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_schedule_audit (p_actor, p_org_id, p_project_id, p_origin, p_engine, p_db_id, p_ref_set, p_ref_id, p_period, p_binding_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING result;
$$;

-- bill/bill/share_add.sql
CREATE OR REPLACE FUNCTION bill_share_add_apply(
  p_org_id u64, p_period u32, p_usage_id u64, p_as_of_ms u64, p_pos u64, p_user_id u64,
  p_cpu_us u128, p_live_byte u64, p_byte_day u128
)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_usage_id AS usage_id
    WHERE EXISTS(SELECT 1 FROM public.bill_usage WHERE id = p_usage_id AND org_id = p_org_id
      AND period = p_period AND as_of_ms = p_as_of_ms AND share_cnt > p_pos)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_share (usage_id, as_of_ms, pos, user_id, cpu_us, live_byte, byte_day)
  SELECT valid.usage_id, p_as_of_ms, p_pos, p_user_id, p_cpu_us, p_live_byte, p_byte_day FROM valid
  ON CONFLICT (usage_id, pos) DO UPDATE
  SET as_of_ms = EXCLUDED.as_of_ms, user_id = EXCLUDED.user_id, cpu_us = EXCLUDED.cpu_us,
      live_byte = EXCLUDED.live_byte, byte_day = EXCLUDED.byte_day
  WHERE public.bill_share.as_of_ms < EXCLUDED.as_of_ms
     OR (public.bill_share.as_of_ms = EXCLUDED.as_of_ms AND public.bill_share.user_id = EXCLUDED.user_id
       AND public.bill_share.cpu_us = EXCLUDED.cpu_us AND public.bill_share.live_byte = EXCLUDED.live_byte
       AND public.bill_share.byte_day = EXCLUDED.byte_day)
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_share_add_apply(u64, u32, u64, u64, u64, u64, u128, u64, u128) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_share_add_audit AS SELECT NULL::u64 AS p_org_id, NULL::u32 AS p_period, NULL::u64 AS p_usage_id, NULL::u64 AS p_as_of_ms, NULL::u64 AS p_pos, NULL::u64 AS p_user_id, NULL::u128 AS p_cpu_us, NULL::u64 AS p_live_byte, NULL::u128 AS p_byte_day, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_share_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_share_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_share_add'), public.audit_log_action_id('bill_share_add'));
BEGIN
  NEW.result := public.bill_share_add_apply(NEW.p_org_id, NEW.p_period, NEW.p_usage_id, NEW.p_as_of_ms, NEW.p_pos, NEW.p_user_id, NEW.p_cpu_us, NEW.p_live_byte, NEW.p_byte_day);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_share_add_trigger INSTEAD OF INSERT ON public.bill_share_add_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_share_add_trigger();
CREATE OR REPLACE FUNCTION public.bill_share_add(p_org_id u64, p_period u32, p_usage_id u64, p_as_of_ms u64, p_pos u64, p_user_id u64, p_cpu_us u128, p_live_byte u64, p_byte_day u128) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_share_add_audit (p_org_id, p_period, p_usage_id, p_as_of_ms, p_pos, p_user_id, p_cpu_us, p_live_byte, p_byte_day) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING result;
$$;

-- bill/bill/share_page.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_share_page(p_usage_id u64, p_as_of_ms u64)
RETURNS TABLE(pos u64, user_id u64, cpu_us u128, live_byte u64, byte_day u128)
LANGUAGE sql STABLE
AS $$
  SELECT s.pos, s.user_id, s.cpu_us, s.live_byte, s.byte_day
  FROM public.bill_share AS s WHERE s.usage_id = p_usage_id AND s.as_of_ms = p_as_of_ms
  ORDER BY s.pos ASC;
$$;

-- bill/bill/spend.sql
-- Membership grants a summary, never a receipt, policy, project list or payment credential.
-- @stream
CREATE OR REPLACE FUNCTION bill_spend(p_actor u64, p_period u32)
RETURNS TABLE(org_id u64, name TEXT, currency TEXT, minor_digits u8, end_ms u64, final_minor u128, as_of_ms u64, estimated_minor u128)
LANGUAGE sql STABLE
AS $$
  SELECT m.org_id,
    COALESCE((SELECT o.name FROM public.org AS o WHERE o.id = m.org_id), ''),
    COALESCE((SELECT f.code FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.org_id = m.org_id AND p.period = p_period), ''),
    COALESCE((SELECT f.minor_digits FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.org_id = m.org_id AND p.period = p_period), 0::u8),
    COALESCE((SELECT s.end_ms FROM public.bill_statement AS s WHERE s.org_id = m.org_id AND s.period = p_period), 0::u64),
    COALESCE((SELECT s.amount_minor FROM public.bill_statement AS s WHERE s.org_id = m.org_id AND s.period = p_period), 0::u128),
    COALESCE((SELECT p.as_of_ms FROM public.bill_policy AS p WHERE p.org_id = m.org_id AND p.period = p_period
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
        WHERE d.org_id = m.org_id AND d.id > p.binding_id AND d.first_period <= p_period)
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage AS b
        WHERE b.org_id = m.org_id AND b.period = p_period AND b.id > p.last_id)), 0::u64),
    COALESCE((SELECT p.estimated_minor FROM public.bill_policy AS p WHERE p.org_id = m.org_id AND p.period = p_period), 0::u128)
  FROM public.org_member AS m WHERE m.uid = p_actor ORDER BY m.org_id ASC;
$$;

-- bill/bill/statement.sql
CREATE OR REPLACE FUNCTION bill_statement(p_actor u64, p_org_id u64, p_period u32)
RETURNS TABLE(id u64, policy_id u64, end_ms u64, cpu_us u128, live_byte u64, byte_day u128, amount_minor u128, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT s.id, s.policy_id, s.end_ms, s.cpu_us, s.live_byte, s.byte_day, s.amount_minor, s.source_ref
  FROM public.bill_statement AS s
  WHERE s.org_id = p_org_id AND s.period = p_period AND (
    EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
    OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role >= 2::u8)
  );
$$;

-- bill/bill/tail.sql
CREATE OR REPLACE FUNCTION bill_tail(p_org_id u64, p_period u32)
RETURNS u64
LANGUAGE sql STABLE
AS $$
  SELECT b.id FROM public.bill_usage AS b WHERE b.period = p_period AND b.org_id = p_org_id ORDER BY b.id DESC LIMIT 1;
$$;

-- bill/bill_channel/add.sql
-- Server-side provisioning only. Replaying a reference cannot reactivate a disabled channel.
CREATE OR REPLACE FUNCTION bill_channel_add_apply(p_merchant_ref TEXT, p_label TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_label AS label WHERE p_label <> '' AND p_merchant_ref <> ''
  )
  INSERT INTO public.bill_channel (merchant_ref, label)
  SELECT p_merchant_ref, valid.label FROM valid
  ON CONFLICT (merchant_ref) DO SELECT RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_channel_add_apply(TEXT, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_channel_add_audit AS SELECT NULL::TEXT AS p_merchant_ref, NULL::TEXT AS p_label, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_channel_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_channel_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_channel_add'), public.audit_log_action_id('bill_channel_add'));
BEGIN
  NEW.result := public.bill_channel_add_apply(NEW.p_merchant_ref, NEW.p_label);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_channel_add_trigger INSTEAD OF INSERT ON public.bill_channel_add_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_channel_add_trigger();
CREATE OR REPLACE FUNCTION public.bill_channel_add(p_merchant_ref TEXT, p_label TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_channel_add_audit (p_merchant_ref, p_label) VALUES ($1, $2) RETURNING result;
$$;

-- bill/bill_channel/currency_set.sql
CREATE OR REPLACE FUNCTION bill_channel_currency_set_apply(p_channel_id u64, p_paid_code TEXT, p_enabled u8)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_channel_id AS channel_id
    WHERE (p_enabled = 1::u8 OR (p_enabled = 0::u8 AND EXISTS(
      SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code
    )))
      AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_paid_code)
  )
  INSERT INTO public.bill_channel_currency (channel_id, paid_code, enabled)
  SELECT valid.channel_id, p_paid_code, p_enabled FROM valid
  ON CONFLICT (channel_id, paid_code) DO UPDATE SET enabled = EXCLUDED.enabled RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_channel_currency_set_apply(u64, TEXT, u8) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_channel_currency_set_audit AS SELECT NULL::u64 AS p_channel_id, NULL::TEXT AS p_paid_code, NULL::u8 AS p_enabled, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_channel_currency_set_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_channel_currency_set_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_channel_currency_set'), public.audit_log_action_id('bill_channel_currency_set'));
BEGIN
  NEW.result := public.bill_channel_currency_set_apply(NEW.p_channel_id, NEW.p_paid_code, NEW.p_enabled);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_channel_currency_set_trigger INSTEAD OF INSERT ON public.bill_channel_currency_set_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_channel_currency_set_trigger();
CREATE OR REPLACE FUNCTION public.bill_channel_currency_set(p_channel_id u64, p_paid_code TEXT, p_enabled u8) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_channel_currency_set_audit (p_channel_id, p_paid_code, p_enabled) VALUES ($1, $2, $3) RETURNING result;
$$;

-- bill/bill_channel/get.sql
CREATE OR REPLACE FUNCTION bill_channel_get(p_id u64)
RETURNS TABLE(label TEXT, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.label, c.enabled FROM public.bill_channel AS c WHERE c.id = p_id;
$$;

-- bill/bill_channel/li.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_channel_li()
RETURNS TABLE(id u64, label TEXT, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.id, c.label, c.enabled FROM public.bill_channel AS c ORDER BY c.id ASC;
$$;

-- bill/bill_channel/set.sql
CREATE OR REPLACE FUNCTION bill_channel_set_apply(p_id u64, p_label TEXT, p_enabled u8)
RETURNS bool
LANGUAGE sql
AS $$
  WITH changed AS (
    UPDATE public.bill_channel SET label = p_label, enabled = p_enabled
    WHERE id = p_id AND p_label <> '' AND p_enabled <= 1::u8 RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.bill_channel_set_apply(u64, TEXT, u8) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_channel_set_audit AS SELECT NULL::u64 AS p_id, NULL::TEXT AS p_label, NULL::u8 AS p_enabled, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.bill_channel_set_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_channel_set_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_channel_set'), public.audit_log_action_id('bill_channel_set'));
BEGIN
  NEW.result := public.bill_channel_set_apply(NEW.p_id, NEW.p_label, NEW.p_enabled);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_channel_set_trigger INSTEAD OF INSERT ON public.bill_channel_set_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_channel_set_trigger();
CREATE OR REPLACE FUNCTION public.bill_channel_set(p_id u64, p_label TEXT, p_enabled u8) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.bill_channel_set_audit (p_id, p_label, p_enabled) VALUES ($1, $2, $3) RETURNING result;
$$;

-- bill/bill_method/add.sql
-- Only the trusted worker may confirm a verified vault reference.
CREATE OR REPLACE FUNCTION bill_method_add_apply(p_actor u64, p_channel_id u64, p_vault_ref TEXT, p_label TEXT)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('uid:' || p_actor::TEXT, 0));
  WITH valid AS (
    SELECT p_actor AS uid WHERE p_vault_ref <> '' AND p_label <> ''
      AND EXISTS(SELECT 1 FROM public.iam_uid WHERE id = p_actor)
      AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id AND enabled = 1::u8)
  )
  INSERT INTO public.bill_method (uid, channel_id, vault_ref, label)
  SELECT valid.uid, p_channel_id, p_vault_ref, p_label FROM valid
  ON CONFLICT (channel_id, vault_ref) DO UPDATE SET uid = EXCLUDED.uid
  WHERE public.bill_method.uid = EXCLUDED.uid AND public.bill_method.active = 1::u8
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_method_add_apply(u64, u64, TEXT, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_method_add_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_channel_id, NULL::TEXT AS p_vault_ref, NULL::TEXT AS p_label, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_method_add_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_method_add_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_method_add'), public.audit_log_action_id('bill_method_add'));
BEGIN
  NEW.result := public.bill_method_add_apply(NEW.p_actor, NEW.p_channel_id, NEW.p_vault_ref, NEW.p_label);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_method_add_trigger INSTEAD OF INSERT ON public.bill_method_add_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_method_add_trigger();
CREATE OR REPLACE FUNCTION public.bill_method_add(p_actor u64, p_channel_id u64, p_vault_ref TEXT, p_label TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_method_add_audit (p_actor, p_channel_id, p_vault_ref, p_label) VALUES ($1, $2, $3, $4) RETURNING result;
$$;

-- bill/bill_method/approve.sql
-- A lower priority number is tried first. Approval also allows reprioritization.
CREATE OR REPLACE FUNCTION bill_method_approve_apply(p_actor u64, p_org_id u64, p_id u64, p_priority u32)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_link SET owner_uid = p_actor, priority = p_priority
    WHERE id = p_id AND org_id = p_org_id AND p_priority > 0::u32
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.id = bill_link.member_id AND m.org_id = p_org_id AND m.uid = bill_link.uid)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = bill_link.currency AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.bill_method AS pm WHERE pm.id = bill_link.method_id AND pm.uid = bill_link.uid AND pm.active = 1::u8
        AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = pm.channel_id AND enabled = 1::u8)
        AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = pm.channel_id AND paid_code = bill_link.currency AND enabled = 1::u8))
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.bill_method_approve_apply(u64, u64, u64, u32) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_method_approve_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_id, NULL::u32 AS p_priority, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.bill_method_approve_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_method_approve_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_method_approve'), public.audit_log_action_id('bill_method_approve'));
BEGIN
  NEW.result := public.bill_method_approve_apply(NEW.p_actor, NEW.p_org_id, NEW.p_id, NEW.p_priority);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_method_approve_trigger INSTEAD OF INSERT ON public.bill_method_approve_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_method_approve_trigger();
CREATE OR REPLACE FUNCTION public.bill_method_approve(p_actor u64, p_org_id u64, p_id u64, p_priority u32) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.bill_method_approve_audit (p_actor, p_org_id, p_id, p_priority) VALUES ($1, $2, $3, $4) RETURNING result;
$$;

-- bill/bill_method/check.sql
-- Trusted worker only. Recheck the selected authorization immediately before each attempt.
CREATE OR REPLACE FUNCTION bill_method_check(p_org_id u64, p_id u64, p_currency TEXT, p_amount_minor u64)
RETURNS TABLE(method_id u64, channel_id u64, vault_ref TEXT)
LANGUAGE sql STABLE AS $$
  SELECT m.id, m.channel_id, m.vault_ref FROM public.bill_link AS l, public.bill_method AS m
  WHERE l.id = p_id AND l.org_id = p_org_id AND l.owner_uid > 0::u64
    AND l.currency = p_currency AND p_amount_minor > 0::u64 AND l.cap_minor >= p_amount_minor
    AND m.id = l.method_id AND m.uid = l.uid AND m.active = 1::u8
    AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = l.owner_uid)
    AND EXISTS(SELECT 1 FROM public.org_member WHERE id = l.member_id AND org_id = p_org_id AND uid = l.uid)
    AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = m.channel_id AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_currency AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = m.channel_id AND paid_code = p_currency AND enabled = 1::u8);
$$;

-- bill/bill_method/detach.sql
-- Serialize against every new association, including pending offers.
CREATE OR REPLACE FUNCTION bill_method_detach_apply(p_actor u64, p_method_id u64)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('method:' || p_method_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_method SET active = 0::u8
    WHERE id = p_method_id AND uid = p_actor AND active = 1::u8
      AND NOT EXISTS(SELECT 1 FROM public.bill_link WHERE method_id = p_method_id)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.bill_method_detach_apply(u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_method_detach_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_method_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.bill_method_detach_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_method_detach_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_method_detach'), public.audit_log_action_id('bill_method_detach'));
BEGIN
  NEW.result := public.bill_method_detach_apply(NEW.p_actor, NEW.p_method_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, 0::u64, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_method_detach_trigger INSTEAD OF INSERT ON public.bill_method_detach_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_method_detach_trigger();
CREATE OR REPLACE FUNCTION public.bill_method_detach(p_actor u64, p_method_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.bill_method_detach_audit (p_actor, p_method_id) VALUES ($1, $2) RETURNING result;
$$;

-- bill/bill_method/li.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_method_li(p_actor u64)
RETURNS TABLE(id u64, channel_id u64, label TEXT, active u8)
LANGUAGE sql STABLE AS $$
  SELECT m.id, m.channel_id, m.label, m.active
  FROM public.bill_method AS m WHERE m.uid = p_actor ORDER BY m.id ASC;
$$;

-- bill/bill_method/linked.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_method_linked(p_actor u64, p_method_id u64)
RETURNS TABLE(id u64, org_id u64, owner_uid u64, priority u32, currency TEXT, cap_minor u64)
LANGUAGE sql STABLE AS $$
  SELECT l.id, l.org_id, l.owner_uid, l.priority, l.currency, l.cap_minor
  FROM public.bill_link AS l WHERE l.method_id = p_method_id AND l.uid = p_actor ORDER BY l.id ASC;
$$;

-- bill/bill_method/offer.sql
CREATE OR REPLACE FUNCTION bill_method_offer_apply(p_actor u64, p_org_id u64, p_method_id u64, p_member_id u64, p_currency TEXT, p_cap_minor u64)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('method:' || p_method_id::TEXT, 0));
  WITH valid AS (
    SELECT p_member_id AS member_id
    WHERE p_cap_minor > 0::u64 AND EXISTS(SELECT 1 FROM public.org_member WHERE id = p_member_id AND uid = p_actor AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.bill_method AS m WHERE m.id = p_method_id AND m.uid = p_actor AND m.active = 1::u8
        AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = m.channel_id AND enabled = 1::u8)
        AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = m.channel_id AND paid_code = p_currency AND enabled = 1::u8))
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_currency AND enabled = 1::u8)
  )
  INSERT INTO public.bill_link (org_id, method_id, uid, member_id, currency, cap_minor)
  SELECT p_org_id, p_method_id, p_actor, valid.member_id, p_currency, p_cap_minor FROM valid
  ON CONFLICT (org_id, method_id) DO UPDATE SET uid = EXCLUDED.uid
  WHERE public.bill_link.uid = EXCLUDED.uid AND public.bill_link.member_id = EXCLUDED.member_id
    AND public.bill_link.currency = EXCLUDED.currency AND public.bill_link.cap_minor = EXCLUDED.cap_minor
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.bill_method_offer_apply(u64, u64, u64, u64, TEXT, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_method_offer_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_method_id, NULL::u64 AS p_member_id, NULL::TEXT AS p_currency, NULL::u64 AS p_cap_minor, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.bill_method_offer_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_method_offer_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_method_offer'), public.audit_log_action_id('bill_method_offer'));
BEGIN
  NEW.result := public.bill_method_offer_apply(NEW.p_actor, NEW.p_org_id, NEW.p_method_id, NEW.p_member_id, NEW.p_currency, NEW.p_cap_minor);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_method_offer_trigger INSTEAD OF INSERT ON public.bill_method_offer_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_method_offer_trigger();
CREATE OR REPLACE FUNCTION public.bill_method_offer(p_actor u64, p_org_id u64, p_method_id u64, p_member_id u64, p_currency TEXT, p_cap_minor u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.bill_method_offer_audit (p_actor, p_org_id, p_method_id, p_member_id, p_currency, p_cap_minor) VALUES ($1, $2, $3, $4, $5, $6) RETURNING result;
$$;

-- bill/bill_method/queue.sql
-- @stream
CREATE OR REPLACE FUNCTION bill_method_queue(p_actor u64, p_org_id u64)
RETURNS TABLE(priority u32, id u64, uid u64, method_id u64, owner_uid u64, currency TEXT, cap_minor u64, label TEXT)
LANGUAGE sql STABLE AS $$
  SELECT l.priority, l.id, l.uid, l.method_id, l.owner_uid, l.currency, l.cap_minor,
    COALESCE((SELECT m.label FROM public.bill_method AS m WHERE m.id = l.method_id), '')
  FROM public.bill_link AS l WHERE l.org_id = p_org_id
    AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
  ORDER BY l.priority ASC, l.id ASC;
$$;

-- bill/bill_method/revoke.sql
CREATE OR REPLACE FUNCTION bill_method_revoke_apply(p_actor u64, p_org_id u64, p_id u64)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    DELETE FROM public.bill_link WHERE id = p_id AND org_id = p_org_id AND
      (uid = p_actor OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor))
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;

REVOKE ALL ON FUNCTION public.bill_method_revoke_apply(u64, u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.bill_method_revoke_audit AS SELECT NULL::u64 AS p_actor, NULL::u64 AS p_org_id, NULL::u64 AS p_id, NULL::BOOLEAN AS result WHERE false;
REVOKE ALL ON public.bill_method_revoke_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.bill_method_revoke_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'bill_method_revoke'), public.audit_log_action_id('bill_method_revoke'));
BEGIN
  NEW.result := public.bill_method_revoke_apply(NEW.p_actor, NEW.p_org_id, NEW.p_id);
  IF NEW.result IS NOT TRUE THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, NEW.p_actor, 0::u64, 0::u64, NEW.p_org_id, 0::u64, 0::u64, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER bill_method_revoke_trigger INSTEAD OF INSERT ON public.bill_method_revoke_audit
FOR EACH ROW EXECUTE FUNCTION public.bill_method_revoke_trigger();
CREATE OR REPLACE FUNCTION public.bill_method_revoke(p_actor u64, p_org_id u64, p_id u64) RETURNS BOOLEAN
LANGUAGE sql AS $$
  INSERT INTO public.bill_method_revoke_audit (p_actor, p_org_id, p_id) VALUES ($1, $2, $3) RETURNING result;
$$;

-- report/report/bind.sql
CREATE OR REPLACE FUNCTION report_bind_apply(p_site_id u64, p_org_id u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (SELECT p_org_id AS org_id WHERE p_org_id > 0::u64)
  INSERT INTO public.report_owner (slot, site_id, org_id)
  SELECT 1::u8, p_site_id, valid.org_id FROM valid
  ON CONFLICT (slot) DO UPDATE SET slot = EXCLUDED.slot
  WHERE public.report_owner.site_id = EXCLUDED.site_id AND public.report_owner.org_id = EXCLUDED.org_id
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.report_bind_apply(u64, u64) FROM PUBLIC;
CREATE OR REPLACE VIEW public.report_bind_audit AS SELECT NULL::u64 AS p_site_id, NULL::u64 AS p_org_id, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.report_bind_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.report_bind_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'report_bind'), public.audit_log_action_id('report_bind'));
BEGIN
  NEW.result := public.report_bind_apply(NEW.p_site_id, NEW.p_org_id);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, NEW.p_site_id, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER report_bind_trigger INSTEAD OF INSERT ON public.report_bind_audit
FOR EACH ROW EXECUTE FUNCTION public.report_bind_trigger();
CREATE OR REPLACE FUNCTION public.report_bind(p_site_id u64, p_org_id u64) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.report_bind_audit (p_site_id, p_org_id) VALUES ($1, $2) RETURNING result;
$$;

-- report/report/get.sql
CREATE OR REPLACE FUNCTION report_get(p_period u32)
RETURNS TABLE(statement_id u64, end_ms u64, cpu_us u128, live_byte u64, byte_day u128, amount_minor u128, currency TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT m.statement_id, m.end_ms, m.cpu_us, m.live_byte, m.byte_day, m.amount_minor, m.currency
  FROM public.report_month AS m WHERE m.period = p_period;
$$;

-- report/report/owner.sql
CREATE OR REPLACE FUNCTION report_owner()
RETURNS TABLE(site_id u64, org_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT o.site_id, o.org_id FROM public.report_owner AS o WHERE o.slot = 1::u8;
$$;

-- report/report/publish.sql
CREATE OR REPLACE FUNCTION report_publish_apply(
  p_site_id u64, p_org_id u64, p_period u32, p_statement_id u64, p_end_ms u64,
  p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_amount_minor u128, p_currency TEXT
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_period AS period WHERE EXISTS(
      SELECT 1 FROM public.report_owner WHERE slot = 1::u8 AND site_id = p_site_id AND org_id = p_org_id
    )
  )
  INSERT INTO public.report_month (period, statement_id, end_ms, cpu_us, live_byte, byte_day, amount_minor, currency)
  SELECT valid.period, p_statement_id, p_end_ms, p_cpu_us, p_live_byte, p_byte_day, p_amount_minor, p_currency FROM valid
  ON CONFLICT (period) DO UPDATE SET period = EXCLUDED.period
  WHERE public.report_month.statement_id = EXCLUDED.statement_id AND public.report_month.end_ms = EXCLUDED.end_ms
    AND public.report_month.cpu_us = EXCLUDED.cpu_us AND public.report_month.live_byte = EXCLUDED.live_byte
    AND public.report_month.byte_day = EXCLUDED.byte_day AND public.report_month.amount_minor = EXCLUDED.amount_minor
    AND public.report_month.currency = EXCLUDED.currency
  RETURNING id;
$$;

REVOKE ALL ON FUNCTION public.report_publish_apply(u64, u64, u32, u64, u64, u128, u64, u128, u128, TEXT) FROM PUBLIC;
CREATE OR REPLACE VIEW public.report_publish_audit AS SELECT NULL::u64 AS p_site_id, NULL::u64 AS p_org_id, NULL::u32 AS p_period, NULL::u64 AS p_statement_id, NULL::u64 AS p_end_ms, NULL::u128 AS p_cpu_us, NULL::u64 AS p_live_byte, NULL::u128 AS p_byte_day, NULL::u128 AS p_amount_minor, NULL::TEXT AS p_currency, NULL::u64 AS result WHERE false;
REVOKE ALL ON public.report_publish_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.report_publish_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = 'report_publish'), public.audit_log_action_id('report_publish'));
BEGIN
  NEW.result := public.report_publish_apply(NEW.p_site_id, NEW.p_org_id, NEW.p_period, NEW.p_statement_id, NEW.p_end_ms, NEW.p_cpu_us, NEW.p_live_byte, NEW.p_byte_day, NEW.p_amount_minor, NEW.p_currency);
  IF NEW.result IS NULL THEN RETURN NEW; END IF;
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, 0::u64, 0::u64, 0::u64, NEW.p_org_id, 0::u64, NEW.p_site_id, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER report_publish_trigger INSTEAD OF INSERT ON public.report_publish_audit
FOR EACH ROW EXECUTE FUNCTION public.report_publish_trigger();
CREATE OR REPLACE FUNCTION public.report_publish(p_site_id u64, p_org_id u64, p_period u32, p_statement_id u64, p_end_ms u64, p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_amount_minor u128, p_currency TEXT) RETURNS u64
LANGUAGE sql AS $$
  INSERT INTO public.report_publish_audit (p_site_id, p_org_id, p_period, p_statement_id, p_end_ms, p_cpu_us, p_live_byte, p_byte_day, p_amount_minor, p_currency) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING result;
$$;

CREATE OR REPLACE FUNCTION public.iam_uid_protect() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'permanent identity in iam_uid';
END;
$$;
CREATE OR REPLACE TRIGGER iam_uid_protect BEFORE DELETE OR TRUNCATE OR UPDATE OF id ON public.iam_uid
FOR EACH STATEMENT EXECUTE FUNCTION public.iam_uid_protect();

