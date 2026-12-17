-- Create a read-only sub-role inheriting the site read-only group role.
CREATE ROLE $[role] LOGIN PASSWORD $[passwd] NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION INHERIT;
GRANT $[ro_role] TO $[role];
