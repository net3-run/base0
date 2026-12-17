-- Check whether a PostgreSQL role exists.
SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = $1);
