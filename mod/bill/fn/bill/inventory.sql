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
