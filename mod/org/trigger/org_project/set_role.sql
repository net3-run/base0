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
