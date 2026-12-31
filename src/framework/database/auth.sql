-- Apply once with a migration owner. Runtime needs no DDL privileges.
BEGIN;
CREATE SCHEMA auth;
CREATE TABLE auth.users (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  username varchar(64) UNIQUE NOT NULL CHECK (username ~ '^[A-Za-z0-9._-]+$'),
  password_hash text NOT NULL CHECK (password_hash LIKE '$argon2id$%' AND length(password_hash) <= 256),
  enabled boolean NOT NULL DEFAULT true
);
CREATE TABLE auth.roles (name varchar(64) PRIMARY KEY);
CREATE TABLE auth.permissions (name varchar(64) PRIMARY KEY);
CREATE TABLE auth.user_roles (
  user_id bigint REFERENCES auth.users ON DELETE CASCADE,
  role varchar(64) REFERENCES auth.roles ON DELETE CASCADE,
  PRIMARY KEY (user_id, role)
);
CREATE TABLE auth.role_permissions (
  role varchar(64) REFERENCES auth.roles ON DELETE CASCADE,
  permission varchar(64) REFERENCES auth.permissions ON DELETE CASCADE,
  PRIMARY KEY (role, permission)
);
CREATE TABLE auth.sessions (
  id varchar(32) PRIMARY KEY,
  digest bytea UNIQUE NOT NULL CHECK (octet_length(digest)=32),
  user_id bigint NOT NULL REFERENCES auth.users ON DELETE CASCADE,
  expires_at bigint NOT NULL
);
CREATE INDEX session_owner_expiry ON auth.sessions(user_id, expires_at DESC);
CREATE INDEX session_expiry ON auth.sessions(expires_at);

INSERT INTO auth.roles VALUES ('Admin'),('Manager'),('Customer');
INSERT INTO auth.permissions VALUES ('account.access'),('admin.access'),('users.read'),('users.manage'),('stream.read');
INSERT INTO auth.role_permissions SELECT 'Admin',name FROM auth.permissions;
INSERT INTO auth.role_permissions VALUES
 ('Manager','admin.access'),('Manager','users.read'),
 ('Customer','account.access'),('Customer','stream.read');

-- A notification is delivered only after commit. Payloads contain no bearer credentials.
CREATE FUNCTION auth.invalidate() RETURNS trigger LANGUAGE plpgsql SET search_path = pg_catalog AS $$
BEGIN
  IF TG_TABLE_NAME='sessions' THEN
    PERFORM pg_notify('auth_invalidated', OLD.id);
  ELSIF TG_TABLE_NAME='users' THEN
    DELETE FROM auth.sessions WHERE user_id = OLD.id;
    PERFORM pg_notify('auth_invalidated', 'user:' || OLD.id);
  ELSIF TG_TABLE_NAME='user_roles' AND TG_OP <> 'UPDATE' THEN
    PERFORM pg_notify('auth_invalidated', 'user:' || COALESCE(NEW.user_id, OLD.user_id));
  ELSE
    PERFORM pg_notify('auth_invalidated','*');
  END IF;
  RETURN NULL;
END $$;
CREATE TRIGGER session_changed AFTER DELETE OR UPDATE ON auth.sessions FOR EACH ROW EXECUTE FUNCTION auth.invalidate();
CREATE TRIGGER account_changed AFTER UPDATE OF password_hash,enabled ON auth.users FOR EACH ROW EXECUTE FUNCTION auth.invalidate();
CREATE TRIGGER roles_changed AFTER INSERT OR UPDATE OR DELETE ON auth.user_roles FOR EACH ROW EXECUTE FUNCTION auth.invalidate();
CREATE TRIGGER permissions_changed AFTER INSERT OR UPDATE OR DELETE ON auth.role_permissions FOR EACH STATEMENT EXECUTE FUNCTION auth.invalidate();
COMMIT;
