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
