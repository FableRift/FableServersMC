CREATE TABLE IF NOT EXISTS workspaces (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  invite_code TEXT NOT NULL UNIQUE,
  owner_device_id TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS devices (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  name TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE,
  role TEXT NOT NULL DEFAULT 'member',
  created_at INTEGER NOT NULL,
  last_seen INTEGER NOT NULL,
  FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_devices_workspace ON devices(workspace_id);

CREATE TABLE IF NOT EXISTS cloud_servers (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL,
  name TEXT NOT NULL,
  loader TEXT NOT NULL,
  mc_version TEXT NOT NULL,
  loader_version TEXT,
  head_revision INTEGER NOT NULL DEFAULT 0,
  current_snapshot_id TEXT,
  created_by TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_cloud_servers_workspace ON cloud_servers(workspace_id);

CREATE TABLE IF NOT EXISTS snapshots (
  id TEXT PRIMARY KEY,
  server_id TEXT NOT NULL,
  revision INTEGER NOT NULL,
  manifest_key TEXT NOT NULL,
  message TEXT NOT NULL DEFAULT '',
  size_bytes INTEGER NOT NULL DEFAULT 0,
  file_count INTEGER NOT NULL DEFAULT 0,
  created_by TEXT NOT NULL,
  created_by_name TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  base_revision INTEGER NOT NULL DEFAULT 0,
  UNIQUE (server_id, revision),
  FOREIGN KEY (server_id) REFERENCES cloud_servers(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_snapshots_server ON snapshots(server_id, revision DESC);

CREATE TABLE IF NOT EXISTS locks (
  server_id TEXT PRIMARY KEY,
  device_id TEXT NOT NULL,
  mode TEXT NOT NULL,
  acquired_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  FOREIGN KEY (server_id) REFERENCES cloud_servers(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS blobs (
  workspace_id TEXT NOT NULL,
  hash TEXT NOT NULL,
  size INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (workspace_id, hash)
);
