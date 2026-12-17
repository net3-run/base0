-- List non-internal sub-role names belonging to a site.
SELECT r.rolname::TEXT
FROM pg_catalog.pg_roles AS r
WHERE left(r.rolname, length($1)) = $1
  AND r.rolname <> $2
ORDER BY r.rolname;
