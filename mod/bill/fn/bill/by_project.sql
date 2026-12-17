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
