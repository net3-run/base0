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
