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
