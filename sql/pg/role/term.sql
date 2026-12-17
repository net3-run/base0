-- Terminate active sessions for a specific PostgreSQL login role (wait synchronously up to 5s).
SELECT pg_catalog.pg_terminate_backend(a.pid, 5000)
FROM pg_catalog.pg_stat_activity AS a
WHERE a.usename = $1
  AND a.pid <> pg_catalog.pg_backend_pid();
