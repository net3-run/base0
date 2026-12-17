-- Record an applied migration version for a scope (idempotent).
CREATE OR REPLACE FUNCTION mig_record(p_scope u8, p_ver u32)
RETURNS void
LANGUAGE sql
AS $$
  INSERT INTO public.mig (scope, ver)
  VALUES (p_scope, p_ver)
  ON CONFLICT (scope, ver) DO NOTHING;
$$;
