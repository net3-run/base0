-- Transfer ownership of public schema and non-extension objects to the site owner,
-- and grant read-only access (including future objects) to the site read-only group.
DO $do$
DECLARE
  r RECORD;
BEGIN
  ALTER SCHEMA public OWNER TO $[role];
  REVOKE CREATE ON SCHEMA public FROM PUBLIC;

  FOR r IN
    SELECT c.relname, c.relkind
    FROM pg_catalog.pg_class AS c
    JOIN pg_catalog.pg_namespace AS n ON n.oid = c.relnamespace
    WHERE n.nspname = 'public'
      AND c.relkind IN ('r', 'p', 'v', 'm', 'S')
      AND NOT EXISTS (
        SELECT 1 FROM pg_catalog.pg_depend AS d
        WHERE d.objid = c.oid AND d.deptype = 'e'
      )
      AND (
        c.relkind <> 'S'
        OR NOT EXISTS (
          SELECT 1 FROM pg_catalog.pg_depend AS d
          WHERE d.objid = c.oid AND d.deptype IN ('a', 'i')
        )
      )
  LOOP
    IF r.relkind IN ('r', 'p') THEN
      EXECUTE format('ALTER TABLE public.%I OWNER TO %I', r.relname, $[role_lit]);
    ELSIF r.relkind = 'v' THEN
      EXECUTE format('ALTER VIEW public.%I OWNER TO %I', r.relname, $[role_lit]);
    ELSIF r.relkind = 'm' THEN
      EXECUTE format('ALTER MATERIALIZED VIEW public.%I OWNER TO %I', r.relname, $[role_lit]);
    ELSIF r.relkind = 'S' THEN
      EXECUTE format('ALTER SEQUENCE public.%I OWNER TO %I', r.relname, $[role_lit]);
    END IF;
  END LOOP;

  FOR r IN
    SELECT p.proname, p.prokind, pg_catalog.pg_get_function_identity_arguments(p.oid) AS args
    FROM pg_catalog.pg_proc AS p
    JOIN pg_catalog.pg_namespace AS n ON n.oid = p.pronamespace
    WHERE n.nspname = 'public'
      AND p.prokind IN ('f', 'p', 'a', 'w')
      AND NOT EXISTS (
        SELECT 1 FROM pg_catalog.pg_depend AS d
        WHERE d.objid = p.oid AND d.deptype = 'e'
      )
  LOOP
    IF r.prokind = 'p' THEN
      EXECUTE format('ALTER PROCEDURE public.%I(%s) OWNER TO %I', r.proname, r.args, $[role_lit]);
    ELSIF r.prokind = 'a' THEN
      EXECUTE format('ALTER AGGREGATE public.%I(%s) OWNER TO %I', r.proname, r.args, $[role_lit]);
    ELSE
      EXECUTE format('ALTER FUNCTION public.%I(%s) OWNER TO %I', r.proname, r.args, $[role_lit]);
    END IF;
  END LOOP;

  GRANT USAGE ON SCHEMA public TO $[ro];
  GRANT SELECT ON ALL TABLES IN SCHEMA public TO $[ro];
  GRANT SELECT ON ALL SEQUENCES IN SCHEMA public TO $[ro];
  ALTER DEFAULT PRIVILEGES FOR ROLE $[role] IN SCHEMA public GRANT SELECT ON TABLES TO $[ro];
  ALTER DEFAULT PRIVILEGES FOR ROLE $[role] IN SCHEMA public GRANT SELECT ON SEQUENCES TO $[ro];
END
$do$;
