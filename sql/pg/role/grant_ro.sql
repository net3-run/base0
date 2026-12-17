-- Restore public SELECT grants to the read-only group after object reassignment.
GRANT SELECT ON ALL TABLES IN SCHEMA public TO $[ro_role];
GRANT SELECT ON ALL SEQUENCES IN SCHEMA public TO $[ro_role];
