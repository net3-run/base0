-- List login roles belonging to a site (primary owner first, then sorted sub-roles)
-- joined with site_role metadata when recorded.
SELECT
  r.rolname::TEXT,
  COALESCE(sr.name, '')::TEXT,
  (r_ro.oid IS NOT NULL
    AND pg_catalog.pg_has_role(r.oid, r_ro.oid, 'MEMBER')
    AND (r_site.oid IS NULL OR NOT pg_catalog.pg_has_role(r.oid, r_site.oid, 'MEMBER'))) AS ro,
  COALESCE(sr.uid, 0::u64),
  COALESCE(sr.op_id, 0::u64),
  COALESCE(sr.ts, 0::u64),
  COALESCE(sr.note, '')::TEXT
FROM pg_catalog.pg_roles AS r
LEFT JOIN pg_catalog.pg_roles AS r_site ON r_site.rolname = $1
LEFT JOIN pg_catalog.pg_roles AS r_ro ON r_ro.rolname = $2
LEFT JOIN public.site_role AS sr
  ON sr.site_id = $4
 AND r.rolname = ($3 || sr.name)
WHERE r.rolcanlogin
  AND (r.rolname = $1 OR left(r.rolname, length($3)) = $3)
ORDER BY (r.rolname <> $1), r.rolname;
