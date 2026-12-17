-- Create a read-write sub-role that inherits and defaults to the primary site owner role.
CREATE ROLE $[role] LOGIN PASSWORD $[passwd] NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION INHERIT;
GRANT $[site_role] TO $[role];
ALTER ROLE $[role] SET role = $[site_role_lit];
