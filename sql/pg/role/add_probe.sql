-- Check whether both the site row and its primary role exist in one round trip.
SELECT
  EXISTS (SELECT 1 FROM public.site WHERE id = $1),
  EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = $2);
