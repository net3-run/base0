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
