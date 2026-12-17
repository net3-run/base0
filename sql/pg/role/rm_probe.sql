-- Probe site database, primary owner role, and read-only role existence in one round trip.
SELECT
  EXISTS (SELECT 1 FROM pg_catalog.pg_database WHERE datname = $1),
  EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = $2),
  EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = $3);
