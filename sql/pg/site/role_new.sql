-- Create the primary login owner role for a site.
CREATE ROLE $[role] LOGIN PASSWORD $[passwd] NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION INHERIT;
