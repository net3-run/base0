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
