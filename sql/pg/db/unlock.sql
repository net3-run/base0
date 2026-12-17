-- Release a session-level advisory lock on the postgres control connection.
SELECT pg_catalog.pg_advisory_unlock($1);
