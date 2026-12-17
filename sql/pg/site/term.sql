-- Terminate active sessions belonging to a site primary role or its sub-roles (wait synchronously up to 5s).
SELECT pg_catalog.pg_terminate_backend(a.pid, 5000)
FROM pg_catalog.pg_stat_activity AS a
WHERE a.pid <> pg_catalog.pg_backend_pid()
  AND (a.usename = $1 OR left(a.usename, length($2)) = $2);
