// Fable Cloud — tiny workspace/sync API for Fable Servers.
//
// D1 holds workspaces, devices, cloud server metadata, snapshots and locks.
// R2 holds content-addressed file blobs and per-revision manifests.
// Auth is a per-device bearer token (only its SHA-256 is stored).

export interface Env {
  DB: D1Database;
  BLOBS: R2Bucket;
}

const MAX_BLOB_BYTES = 90 * 1024 * 1024; // keep below the Workers request body limit
const MAX_FILES_PER_SNAPSHOT = 50_000;
const MAX_LOCK_TTL = 12 * 60 * 60;

type DeviceRow = {
  id: string;
  workspace_id: string;
  name: string;
  role: string;
  created_at: number;
  last_seen: number;
};

type WorkspaceRow = {
  id: string;
  name: string;
  invite_code: string;
  owner_device_id: string;
  created_at: number;
};

type ServerRow = {
  id: string;
  workspace_id: string;
  name: string;
  loader: string;
  mc_version: string;
  loader_version: string | null;
  head_revision: number;
  current_snapshot_id: string | null;
  created_by: string;
  created_at: number;
  updated_at: number;
};

type LockRow = {
  server_id: string;
  device_id: string;
  mode: string;
  acquired_at: number;
  expires_at: number;
  device_name?: string;
};

class HttpError extends Error {
  status: number;
  code: string;
  extra?: Record<string, unknown>;
  constructor(status: number, code: string, message: string, extra?: Record<string, unknown>) {
    super(message);
    this.status = status;
    this.code = code;
    this.extra = extra;
  }
}

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET,POST,PUT,DELETE,OPTIONS",
  "Access-Control-Allow-Headers": "Authorization,Content-Type",
  "Access-Control-Max-Age": "86400",
};

function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8", ...CORS },
  });
}

function empty(status = 204): Response {
  return new Response(null, { status, headers: CORS });
}

function errorResponse(e: unknown): Response {
  if (e instanceof HttpError) {
    return json({ error: e.code, message: e.message, ...(e.extra || {}) }, e.status);
  }
  console.error("Unhandled error", e);
  return json({ error: "internal", message: "Internal server error" }, 500);
}

async function readJson<T = Record<string, unknown>>(req: Request): Promise<T> {
  try {
    return (await req.json()) as T;
  } catch {
    throw new HttpError(400, "bad_json", "Request body must be valid JSON");
  }
}

function nowSec(): number {
  return Math.floor(Date.now() / 1000);
}

async function sha256Hex(data: string | ArrayBuffer): Promise<string> {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function randomToken(): string {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  return [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function randomId(): string {
  return crypto.randomUUID();
}

function makeInviteCode(): string {
  const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  const bytes = new Uint8Array(8);
  crypto.getRandomValues(bytes);
  return [...bytes].map((b) => alphabet[b % alphabet.length]).join("");
}

async function uniqueInviteCode(env: Env): Promise<string> {
  for (let i = 0; i < 10; i++) {
    const code = makeInviteCode();
    const existing = await env.DB.prepare("SELECT 1 FROM workspaces WHERE invite_code = ?1").bind(code).first();
    if (!existing) return code;
  }
  throw new HttpError(500, "invite_code", "Could not allocate an invite code");
}

async function authenticate(req: Request, env: Env): Promise<{ device: DeviceRow; workspace: WorkspaceRow }> {
  const header = req.headers.get("Authorization") || "";
  const match = /^Bearer\s+(.+)$/i.exec(header.trim());
  if (!match) throw new HttpError(401, "unauthorized", "Missing device token");
  const tokenHash = await sha256Hex(match[1].trim());
  const device = await env.DB.prepare(
    "SELECT id, workspace_id, name, role, created_at, last_seen FROM devices WHERE token_hash = ?1"
  )
    .bind(tokenHash)
    .first<DeviceRow>();
  if (!device) throw new HttpError(401, "unauthorized", "Device token is invalid or was revoked");
  const workspace = await env.DB.prepare(
    "SELECT id, name, invite_code, owner_device_id, created_at FROM workspaces WHERE id = ?1"
  )
    .bind(device.workspace_id)
    .first<WorkspaceRow>();
  if (!workspace) throw new HttpError(401, "unauthorized", "Workspace no longer exists");
  // Best-effort last-seen update.
  const now = nowSec();
  if (now - device.last_seen > 60) {
    await env.DB.prepare("UPDATE devices SET last_seen = ?1 WHERE id = ?2").bind(now, device.id).run();
  }
  return { device, workspace };
}

function deviceView(d: DeviceRow) {
  return {
    id: d.id,
    name: d.name,
    role: d.role,
    createdAt: d.created_at,
    lastSeen: d.last_seen,
  };
}

function workspaceView(w: WorkspaceRow) {
  return {
    id: w.id,
    name: w.name,
    inviteCode: w.invite_code,
    ownerDeviceId: w.owner_device_id,
    createdAt: w.created_at,
  };
}

function serverView(s: ServerRow, extra: Record<string, unknown> = {}) {
  return {
    id: s.id,
    name: s.name,
    loader: s.loader,
    mcVersion: s.mc_version,
    loaderVersion: s.loader_version,
    headRevision: s.head_revision,
    currentSnapshotId: s.current_snapshot_id,
    createdBy: s.created_by,
    createdAt: s.created_at,
    updatedAt: s.updated_at,
    ...extra,
  };
}

async function loadServer(env: Env, workspaceId: string, serverId: string): Promise<ServerRow> {
  const row = await env.DB.prepare(
    "SELECT * FROM cloud_servers WHERE id = ?1 AND workspace_id = ?2"
  )
    .bind(serverId, workspaceId)
    .first<ServerRow>();
  if (!row) throw new HttpError(404, "not_found", "Cloud server not found");
  return row;
}

async function getLock(env: Env, serverId: string): Promise<LockRow | null> {
  const lock = await env.DB.prepare(
    `SELECT l.server_id, l.device_id, l.mode, l.acquired_at, l.expires_at, d.name AS device_name
     FROM locks l LEFT JOIN devices d ON d.id = l.device_id
     WHERE l.server_id = ?1`
  )
    .bind(serverId)
    .first<LockRow>();
  if (!lock) return null;
  if (lock.expires_at <= nowSec()) {
    await env.DB.prepare("DELETE FROM locks WHERE server_id = ?1 AND expires_at <= ?2")
      .bind(serverId, nowSec())
      .run();
    return null;
  }
  return lock;
}

function lockView(lock: LockRow | null) {
  if (!lock) return null;
  return {
    serverId: lock.server_id,
    deviceId: lock.device_id,
    deviceName: lock.device_name || "Unknown device",
    mode: lock.mode,
    acquiredAt: lock.acquired_at,
    expiresAt: lock.expires_at,
  };
}

async function requireNoForeignLock(env: Env, serverId: string, deviceId: string): Promise<void> {
  const lock = await getLock(env, serverId);
  if (lock && lock.device_id !== deviceId) {
    throw new HttpError(409, "locked", `Server is locked by ${lock.device_name || "another device"} (${lock.mode})`, {
      lock: lockView(lock),
    });
  }
}

function safeRelPath(path: unknown): string {
  if (typeof path !== "string") throw new HttpError(400, "bad_path", "File path must be a string");
  const p = path.replace(/\\/g, "/").replace(/^\/+/, "");
  if (!p || p.includes("\0") || p.split("/").some((seg) => seg === ".." || seg === "")) {
    throw new HttpError(400, "bad_path", `Unsafe file path: ${path}`);
  }
  return p;
}

function validHash(hash: unknown): string {
  if (typeof hash !== "string" || !/^[0-9a-f]{64}$/.test(hash)) {
    throw new HttpError(400, "bad_hash", "Expected a lowercase SHA-256 hex hash");
  }
  return hash;
}

type FileEntry = { path: string; hash: string; size: number; executable?: boolean };

function normalizeFiles(input: unknown): FileEntry[] {
  if (!Array.isArray(input)) throw new HttpError(400, "bad_files", "files must be an array");
  if (input.length > MAX_FILES_PER_SNAPSHOT) {
    throw new HttpError(413, "too_many_files", `A snapshot can contain at most ${MAX_FILES_PER_SNAPSHOT} files`);
  }
  const seen = new Set<string>();
  const files: FileEntry[] = [];
  for (const raw of input) {
    const f = raw as Record<string, unknown>;
    const path = safeRelPath(f?.path);
    if (seen.has(path)) throw new HttpError(400, "duplicate_path", `Duplicate path in snapshot: ${path}`);
    seen.add(path);
    const size = Number(f?.size);
    if (!Number.isFinite(size) || size < 0) throw new HttpError(400, "bad_size", `Invalid size for ${path}`);
    const executable = Boolean(f?.executable);
    files.push({ path, hash: validHash(f?.hash), size, ...(executable ? { executable: true } : {}) });
  }
  return files;
}

// ---------------------------------------------------------------------------
// Route handlers
// ---------------------------------------------------------------------------

async function createWorkspace(req: Request, env: Env): Promise<Response> {
  const body = await readJson<{ name?: string; deviceName?: string }>(req);
  const name = String(body.name || "").trim() || "My Minecraft Server Workspace";
  const deviceName = String(body.deviceName || "").trim() || "My PC";
  if (name.length > 80) throw new HttpError(400, "bad_name", "Workspace name is too long");
  if (deviceName.length > 60) throw new HttpError(400, "bad_name", "Device name is too long");

  const workspaceId = randomId();
  const deviceId = randomId();
  const token = randomToken();
  const tokenHash = await sha256Hex(token);
  const inviteCode = await uniqueInviteCode(env);
  const now = nowSec();

  await env.DB.batch([
    env.DB.prepare(
      "INSERT INTO workspaces (id, name, invite_code, owner_device_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5)"
    ).bind(workspaceId, name, inviteCode, deviceId, now),
    env.DB.prepare(
      "INSERT INTO devices (id, workspace_id, name, token_hash, role, created_at, last_seen) VALUES (?1, ?2, ?3, ?4, 'admin', ?5, ?6)"
    ).bind(deviceId, workspaceId, deviceName, tokenHash, now, now),
  ]);

  return json(
    {
      workspace: { id: workspaceId, name, inviteCode, ownerDeviceId: deviceId, createdAt: now },
      device: { id: deviceId, name: deviceName, role: "admin", createdAt: now, lastSeen: now },
      deviceToken: token,
    },
    201
  );
}

async function joinWorkspace(req: Request, env: Env): Promise<Response> {
  const body = await readJson<{ inviteCode?: string; deviceName?: string }>(req);
  const inviteCode = String(body.inviteCode || "").trim().toUpperCase();
  const deviceName = String(body.deviceName || "").trim() || "My PC";
  if (!inviteCode) throw new HttpError(400, "bad_invite", "Invite code is required");
  if (deviceName.length > 60) throw new HttpError(400, "bad_name", "Device name is too long");

  const workspace = await env.DB.prepare(
    "SELECT id, name, invite_code, owner_device_id, created_at FROM workspaces WHERE invite_code = ?1"
  )
    .bind(inviteCode)
    .first<WorkspaceRow>();
  if (!workspace) throw new HttpError(404, "bad_invite", "That invite code is not valid");

  const deviceId = randomId();
  const token = randomToken();
  const tokenHash = await sha256Hex(token);
  const now = nowSec();
  await env.DB.prepare(
    "INSERT INTO devices (id, workspace_id, name, token_hash, role, created_at, last_seen) VALUES (?1, ?2, ?3, ?4, 'member', ?5, ?6)"
  )
    .bind(deviceId, workspace.id, deviceName, tokenHash, now, now)
    .run();

  return json(
    {
      workspace: workspaceView(workspace),
      device: { id: deviceId, name: deviceName, role: "member", createdAt: now, lastSeen: now },
      deviceToken: token,
    },
    201
  );
}

async function listServers(env: Env, workspace: WorkspaceRow): Promise<Response> {
  const { results } = await env.DB.prepare(
    `SELECT s.*,
       (SELECT COUNT(*) FROM snapshots sn WHERE sn.server_id = s.id) AS snapshot_count
     FROM cloud_servers s WHERE s.workspace_id = ?1 ORDER BY s.updated_at DESC, s.name COLLATE NOCASE ASC`
  )
    .bind(workspace.id)
    .all<ServerRow & { snapshot_count: number }>();
  const out = [];
  for (const s of results || []) {
    const lock = await getLock(env, s.id);
    const latestRow = await env.DB.prepare(
      "SELECT id, revision, message, size_bytes, file_count, created_by, created_by_name, created_at, base_revision FROM snapshots WHERE server_id = ?1 ORDER BY revision DESC LIMIT 1"
    )
      .bind(s.id)
      .first<any>();
    const latest = latestRow
      ? {
          id: latestRow.id,
          revision: latestRow.revision,
          message: latestRow.message,
          sizeBytes: latestRow.size_bytes,
          fileCount: latestRow.file_count,
          createdBy: latestRow.created_by,
          createdByName: latestRow.created_by_name,
          createdAt: latestRow.created_at,
          baseRevision: latestRow.base_revision,
        }
      : null;
    out.push(
      serverView(s, {
        snapshotCount: s.snapshot_count,
        lock: lockView(lock),
        latestSnapshot: latest,
      })
    );
  }
  return json({ servers: out });
}

async function createServer(req: Request, env: Env, workspace: WorkspaceRow, device: DeviceRow): Promise<Response> {
  const body = await readJson<{ name?: string; loader?: string; mcVersion?: string; loaderVersion?: string | null }>(req);
  const name = String(body.name || "").trim();
  const loader = String(body.loader || "").trim();
  const mcVersion = String(body.mcVersion || "").trim();
  const loaderVersion = body.loaderVersion ? String(body.loaderVersion) : null;
  if (!name || name.length > 60) throw new HttpError(400, "bad_name", "Server name is required (max 60 characters)");
  if (!loader || !mcVersion) throw new HttpError(400, "bad_request", "loader and mcVersion are required");
  const id = randomId();
  const now = nowSec();
  await env.DB.prepare(
    `INSERT INTO cloud_servers (id, workspace_id, name, loader, mc_version, loader_version, head_revision, current_snapshot_id, created_by, created_at, updated_at)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, NULL, ?7, ?8, ?8)`
  )
    .bind(id, workspace.id, name, loader, mcVersion, loaderVersion, device.id, now)
    .run();
  const server = await loadServer(env, workspace.id, id);
  return json({ server: serverView(server, { lock: null, snapshotCount: 0, latestSnapshot: null }) }, 201);
}

async function deleteServer(env: Env, workspace: WorkspaceRow, device: DeviceRow, serverId: string): Promise<Response> {
  const server = await loadServer(env, workspace.id, serverId);
  if (device.role !== "admin" && server.created_by !== device.id) {
    throw new HttpError(403, "forbidden", "Only the workspace admin or the server creator can delete a cloud server");
  }
  await requireNoForeignLock(env, serverId, device.id);
  const { results } = await env.DB.prepare("SELECT manifest_key FROM snapshots WHERE server_id = ?1")
    .bind(serverId)
    .all<{ manifest_key: string }>();
  for (const row of results || []) {
    await env.BLOBS.delete(row.manifest_key);
  }
  await env.DB.prepare("DELETE FROM cloud_servers WHERE id = ?1 AND workspace_id = ?2")
    .bind(serverId, workspace.id)
    .run();
  return json({ deleted: true });
}

async function getServerDetail(env: Env, workspace: WorkspaceRow, serverId: string): Promise<Response> {
  const server = await loadServer(env, workspace.id, serverId);
  const { results } = await env.DB.prepare(
    `SELECT id, revision, message, size_bytes, file_count, created_by, created_by_name, created_at, base_revision
     FROM snapshots WHERE server_id = ?1 ORDER BY revision DESC LIMIT 50`
  )
    .bind(serverId)
    .all();
  const snapshots = (results || []).map((s: any) => ({
    id: s.id,
    revision: s.revision,
    message: s.message,
    sizeBytes: s.size_bytes,
    fileCount: s.file_count,
    createdBy: s.created_by,
    createdByName: s.created_by_name,
    createdAt: s.created_at,
    baseRevision: s.base_revision,
  }));
  const lock = await getLock(env, serverId);
  return json({
    server: serverView(server, { lock: lockView(lock), snapshots }),
    lock: lockView(lock),
    snapshots,
  });
}

async function getSnapshot(env: Env, workspace: WorkspaceRow, serverId: string, revParam: string): Promise<Response> {
  await loadServer(env, workspace.id, serverId);
  let snap: any;
  if (revParam === "head") {
    snap = await env.DB.prepare(
      "SELECT * FROM snapshots WHERE server_id = ?1 ORDER BY revision DESC LIMIT 1"
    )
      .bind(serverId)
      .first();
  } else {
    const rev = Number(revParam);
    if (!Number.isInteger(rev) || rev < 1) throw new HttpError(400, "bad_revision", "Revision must be a positive integer");
    snap = await env.DB.prepare("SELECT * FROM snapshots WHERE server_id = ?1 AND revision = ?2")
      .bind(serverId, rev)
      .first();
  }
  if (!snap) throw new HttpError(404, "not_found", "Snapshot not found");
  const obj = await env.BLOBS.get(snap.manifest_key);
  if (!obj) throw new HttpError(500, "manifest_missing", "Snapshot manifest is missing from storage");
  const manifest = await obj.json();
  return json({
    snapshot: {
      id: snap.id,
      revision: snap.revision,
      message: snap.message,
      sizeBytes: snap.size_bytes,
      fileCount: snap.file_count,
      createdBy: snap.created_by,
      createdByName: snap.created_by_name,
      createdAt: snap.created_at,
      baseRevision: snap.base_revision,
    },
    manifest,
  });
}

async function prepareSync(req: Request, env: Env, workspace: WorkspaceRow, device: DeviceRow, serverId: string): Promise<Response> {
  const server = await loadServer(env, workspace.id, serverId);
  await requireNoForeignLock(env, serverId, device.id);
  const body = await readJson<{ baseRevision?: number; files?: unknown }>(req);
  const baseRevision = Number(body.baseRevision ?? 0);
  if (!Number.isInteger(baseRevision) || baseRevision < 0) {
    throw new HttpError(400, "bad_revision", "baseRevision must be a non-negative integer");
  }
  if (server.head_revision !== baseRevision) {
    throw new HttpError(409, "conflict", "Cloud has a newer revision than your base revision", {
      headRevision: server.head_revision,
      baseRevision,
    });
  }
  const hashes = Array.from(new Set((body.files as any[] | undefined || []).map((f) => validHash(f?.hash))));
  const missing: string[] = [];
  const CHUNK = 90;
  for (let i = 0; i < hashes.length; i += CHUNK) {
    const chunk = hashes.slice(i, i + CHUNK);
    const placeholders = chunk.map((_, idx) => `?${idx + 2}`).join(",");
    const { results } = await env.DB.prepare(
      `SELECT hash FROM blobs WHERE workspace_id = ?1 AND hash IN (${placeholders})`
    )
      .bind(workspace.id, ...chunk)
      .all<{ hash: string }>();
    const have = new Set((results || []).map((r) => r.hash));
    for (const h of chunk) if (!have.has(h)) missing.push(h);
  }
  return json({ headRevision: server.head_revision, missing });
}

async function commitSnapshot(req: Request, env: Env, workspace: WorkspaceRow, device: DeviceRow, serverId: string): Promise<Response> {
  const server = await loadServer(env, workspace.id, serverId);
  await requireNoForeignLock(env, serverId, device.id);
  const body = await readJson<{
    baseRevision?: number;
    message?: string;
    files?: unknown;
    meta?: unknown;
    mode?: string;
  }>(req);
  const baseRevision = Number(body.baseRevision ?? 0);
  if (!Number.isInteger(baseRevision) || baseRevision < 0) {
    throw new HttpError(400, "bad_revision", "baseRevision must be a non-negative integer");
  }
  if (server.head_revision !== baseRevision) {
    throw new HttpError(409, "conflict", "Cloud has a newer revision than your base revision", {
      headRevision: server.head_revision,
      baseRevision,
    });
  }
  const files = normalizeFiles(body.files);
  const missingBlobs: string[] = [];
  const hashes = Array.from(new Set(files.map((f) => f.hash)));
  for (let i = 0; i < hashes.length; i += 90) {
    const chunk = hashes.slice(i, i + 90);
    const placeholders = chunk.map((_, idx) => `?${idx + 2}`).join(",");
    const { results } = await env.DB.prepare(
      `SELECT hash FROM blobs WHERE workspace_id = ?1 AND hash IN (${placeholders})`
    )
      .bind(workspace.id, ...chunk)
      .all<{ hash: string }>();
    const have = new Set((results || []).map((r) => r.hash));
    for (const h of chunk) if (!have.has(h)) missingBlobs.push(h);
  }
  if (missingBlobs.length) {
    throw new HttpError(400, "missing_blobs", "Some file contents have not been uploaded yet", {
      hashes: missingBlobs.slice(0, 200),
      missingCount: missingBlobs.length,
    });
  }

  const revision = baseRevision + 1;
  const snapshotId = randomId();
  const now = nowSec();
  const mode = body.mode === "smart" ? "smart" : "full";
  const manifestKey = `${workspace.id}/manifests/${serverId}/${revision}-${snapshotId}.json`;
  const message = String(body.message || "").slice(0, 300);
  const totalSize = files.reduce((sum, f) => sum + f.size, 0);
  const manifest = {
    format: 1,
    serverId,
    revision,
    createdAt: now,
    message,
    mode,
    baseRevision,
    meta: body.meta ?? {},
    files,
  };
  await env.BLOBS.put(manifestKey, JSON.stringify(manifest), {
    httpMetadata: { contentType: "application/json" },
  });

  // Update server display metadata from the portable server config when available.
  const meta = (body.meta || {}) as any;
  const nextName = typeof meta.name === "string" && meta.name.trim() ? meta.name.trim().slice(0, 60) : server.name;
  const nextLoader = typeof meta.loader === "string" && meta.loader ? meta.loader : server.loader;
  const nextMc = typeof meta.mcVersion === "string" && meta.mcVersion ? meta.mcVersion : server.mc_version;
  const nextLoaderVersion = meta.loaderVersion !== undefined ? (meta.loaderVersion ? String(meta.loaderVersion) : null) : server.loader_version;

  await env.DB.batch([
    env.DB.prepare(
      `INSERT INTO snapshots (id, server_id, revision, manifest_key, message, size_bytes, file_count, created_by, created_by_name, created_at, base_revision)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)`
    ).bind(snapshotId, serverId, revision, manifestKey, message, totalSize, files.length, device.id, device.name, now, baseRevision),
    env.DB.prepare(
      `UPDATE cloud_servers SET head_revision = ?1, current_snapshot_id = ?2, updated_at = ?3,
         name = ?4, loader = ?5, mc_version = ?6, loader_version = ?7
       WHERE id = ?8 AND workspace_id = ?9`
    ).bind(revision, snapshotId, now, nextName, nextLoader, nextMc, nextLoaderVersion, serverId, workspace.id),
  ]);

  return json({
    snapshot: {
      id: snapshotId,
      revision,
      message,
      sizeBytes: totalSize,
      fileCount: files.length,
      createdBy: device.id,
      createdByName: device.name,
      createdAt: now,
      baseRevision,
    },
    headRevision: revision,
  }, 201);
}

async function putBlob(req: Request, env: Env, workspace: WorkspaceRow, hash: string): Promise<Response> {
  validHash(hash);
  const declared = Number(req.headers.get("Content-Length") || "0");
  if (declared > MAX_BLOB_BYTES) {
    throw new HttpError(413, "too_large", `Files larger than ${Math.round(MAX_BLOB_BYTES / 1024 / 1024)} MB are not supported by the sync API`);
  }
  const buf = await req.arrayBuffer();
  if (buf.byteLength > MAX_BLOB_BYTES) {
    throw new HttpError(413, "too_large", `Files larger than ${Math.round(MAX_BLOB_BYTES / 1024 / 1024)} MB are not supported by the sync API`);
  }
  const actual = await sha256Hex(buf);
  if (actual !== hash) throw new HttpError(400, "hash_mismatch", "Uploaded content does not match its SHA-256 hash");
  const key = `${workspace.id}/blobs/${hash}`;
  const existing = await env.DB.prepare("SELECT size FROM blobs WHERE workspace_id = ?1 AND hash = ?2")
    .bind(workspace.id, hash)
    .first<{ size: number }>();
  if (!existing) {
    await env.BLOBS.put(key, buf, {
      httpMetadata: { contentType: "application/octet-stream", cacheControl: "public, max-age=31536000, immutable" },
    });
    await env.DB.prepare("INSERT OR IGNORE INTO blobs (workspace_id, hash, size, created_at) VALUES (?1, ?2, ?3, ?4)")
      .bind(workspace.id, hash, buf.byteLength, nowSec())
      .run();
  }
  return json({ hash, size: buf.byteLength, existed: Boolean(existing) });
}

async function getBlob(req: Request, env: Env, workspace: WorkspaceRow, hash: string): Promise<Response> {
  validHash(hash);
  const key = `${workspace.id}/blobs/${hash}`;
  if (req.method === "HEAD") {
    const head = await env.BLOBS.head(key);
    return new Response(null, {
      status: head ? 200 : 404,
      headers: { ...CORS, ...(head ? { "Content-Length": String(head.size) } : {}) },
    });
  }
  const obj = await env.BLOBS.get(key);
  if (!obj) throw new HttpError(404, "not_found", "Blob not found");
  const headers = new Headers(CORS);
  headers.set("Content-Type", "application/octet-stream");
  headers.set("Cache-Control", "public, max-age=31536000, immutable");
  headers.set("Content-Length", String(obj.size));
  return new Response(obj.body, { headers });
}

async function acquireLock(req: Request, env: Env, workspace: WorkspaceRow, device: DeviceRow, serverId: string): Promise<Response> {
  const server = await loadServer(env, workspace.id, serverId);
  const body = await readJson<{ mode?: string; ttlSecs?: number }>(req);
  const mode = body.mode === "edit" ? "edit" : "host";
  const ttlRaw = Number(body.ttlSecs ?? (mode === "edit" ? 12 * 60 * 60 : 180));
  const ttl = Math.max(30, Math.min(MAX_LOCK_TTL, Number.isFinite(ttlRaw) ? Math.floor(ttlRaw) : 180));
  const now = nowSec();
  const existing = await getLock(env, serverId);
  if (existing && existing.device_id !== device.id) {
    throw new HttpError(409, "locked", `Server is locked by ${existing.device_name || "another device"} (${existing.mode})`, {
      lock: lockView(existing),
      headRevision: server.head_revision,
    });
  }
  if (existing && existing.device_id === device.id && existing.mode !== mode) {
    throw new HttpError(409, "lock_mode", existing.mode === "edit"
      ? "You have an active singleplayer checkout on this server. Check it in before hosting."
      : "This server is currently being hosted from this device. Stop it before checking out the world.",
      { lock: lockView(existing), headRevision: server.head_revision });
  }
  const expiresAt = now + ttl;
  await env.DB.prepare(
    `INSERT INTO locks (server_id, device_id, mode, acquired_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)
     ON CONFLICT(server_id) DO UPDATE SET device_id = excluded.device_id, mode = excluded.mode,
       acquired_at = excluded.acquired_at, expires_at = excluded.expires_at`
  )
    .bind(serverId, device.id, mode, now, expiresAt)
    .run();
  const lock = await getLock(env, serverId);
  return json({ lock: lockView(lock), headRevision: server.head_revision });
}

async function renewLock(req: Request, env: Env, workspace: WorkspaceRow, device: DeviceRow, serverId: string): Promise<Response> {
  const server = await loadServer(env, workspace.id, serverId);
  const body = await readJson<{ mode?: string; ttlSecs?: number }>(req);
  const mode = body.mode === "edit" ? "edit" : "host";
  const ttlRaw = Number(body.ttlSecs ?? (mode === "edit" ? 12 * 60 * 60 : 180));
  const ttl = Math.max(30, Math.min(MAX_LOCK_TTL, Number.isFinite(ttlRaw) ? Math.floor(ttlRaw) : 180));
  const existing = await getLock(env, serverId);
  if (!existing || existing.device_id !== device.id || existing.mode !== mode) {
    throw new HttpError(409, "lock_lost", existing
      ? `Lock is no longer held by this device (now: ${existing.device_name || "another device"}, ${existing.mode})`
      : "Lock is no longer held by this device",
      { lock: lockView(existing), headRevision: server.head_revision });
  }
  const expiresAt = nowSec() + ttl;
  await env.DB.prepare("UPDATE locks SET expires_at = ?1 WHERE server_id = ?2 AND device_id = ?3 AND mode = ?4")
    .bind(expiresAt, serverId, device.id, mode)
    .run();
  const lock = await getLock(env, serverId);
  return json({ lock: lockView(lock), headRevision: server.head_revision });
}

async function releaseLock(req: Request, env: Env, workspace: WorkspaceRow, device: DeviceRow, serverId: string): Promise<Response> {
  await loadServer(env, workspace.id, serverId);
  let mode: string | null = null;
  try {
    const body = await req.json<{ mode?: string }>();
    mode = body?.mode || null;
  } catch {
    mode = null;
  }
  const existing = await getLock(env, serverId);
  if (!existing) return json({ released: true, alreadyFree: true });
  if (existing.device_id !== device.id) {
    // Releasing someone else's lock is a no-op for safety, not an escalation.
    return json({ released: false, lock: lockView(existing) });
  }
  if (mode && existing.mode !== mode) {
    return json({ released: false, error: "lock_mode", lock: lockView(existing) });
  }
  await env.DB.prepare("DELETE FROM locks WHERE server_id = ?1 AND device_id = ?2").bind(serverId, device.id).run();
  return json({ released: true });
}

async function rotateInvite(env: Env, workspace: WorkspaceRow, device: DeviceRow): Promise<Response> {
  if (device.role !== "admin") throw new HttpError(403, "forbidden", "Only the workspace admin can rotate the invite code");
  const inviteCode = await uniqueInviteCode(env);
  await env.DB.prepare("UPDATE workspaces SET invite_code = ?1 WHERE id = ?2").bind(inviteCode, workspace.id).run();
  const updated = { ...workspace, invite_code: inviteCode };
  return json({ workspace: workspaceView(updated) });
}

async function listDevices(env: Env, workspace: WorkspaceRow): Promise<Response> {
  const { results } = await env.DB.prepare(
    "SELECT id, workspace_id, name, role, created_at, last_seen FROM devices WHERE workspace_id = ?1 ORDER BY created_at ASC"
  )
    .bind(workspace.id)
    .all<DeviceRow>();
  return json({ devices: (results || []).map(deviceView) });
}

async function revokeDevice(env: Env, workspace: WorkspaceRow, device: DeviceRow, targetId: string): Promise<Response> {
  if (device.role !== "admin") throw new HttpError(403, "forbidden", "Only the workspace admin can remove devices");
  if (targetId === device.id) throw new HttpError(400, "self_revoke", "You cannot remove the device you are using");
  const target = await env.DB.prepare("SELECT id, workspace_id, name, role, created_at, last_seen FROM devices WHERE id = ?1 AND workspace_id = ?2")
    .bind(targetId, workspace.id)
    .first<DeviceRow>();
  if (!target) throw new HttpError(404, "not_found", "Device not found");
  if (target.id === workspace.owner_device_id) {
    throw new HttpError(400, "owner_revoke", "The workspace owner device cannot be removed");
  }
  await env.DB.batch([
    env.DB.prepare("DELETE FROM locks WHERE device_id = ?1").bind(targetId),
    env.DB.prepare("DELETE FROM devices WHERE id = ?1 AND workspace_id = ?2").bind(targetId, workspace.id),
  ]);
  return json({ revoked: true });
}

async function handle(req: Request, env: Env): Promise<Response> {
  if (req.method === "OPTIONS") return empty();
  const url = new URL(req.url);
  const parts = url.pathname.split("/").filter(Boolean);
  const method = req.method.toUpperCase();

  if (parts.length === 1 && parts[0] === "health" && method === "GET") {
    return json({ ok: true, service: "fable-cloud", version: 1, time: nowSec() });
  }
  if (parts[0] !== "api") {
    // Also accept un-prefixed routes (the desktop client always uses /api).
  } else {
    parts.shift();
  }

  if (parts[0] === "workspaces" && parts.length === 1 && method === "POST") {
    return createWorkspace(req, env);
  }
  if (parts[0] === "workspaces" && parts[1] === "join" && method === "POST") {
    return joinWorkspace(req, env);
  }

  const { device, workspace } = await authenticate(req, env);

  if (parts[0] === "me" && method === "GET") {
    const { results } = await env.DB.prepare(
      "SELECT id, workspace_id, name, role, created_at, last_seen FROM devices WHERE workspace_id = ?1 ORDER BY created_at ASC"
    )
      .bind(workspace.id)
      .all<DeviceRow>();
    return json({ workspace: workspaceView(workspace), device: deviceView(device), devices: (results || []).map(deviceView) });
  }
  if (parts[0] === "workspace" && parts[1] === "invite" && parts[2] === "rotate" && method === "POST") {
    return rotateInvite(env, workspace, device);
  }
  if (parts[0] === "workspace" && parts[1] === "devices") {
    if (parts.length === 2 && method === "GET") return listDevices(env, workspace);
    if (parts.length === 3 && method === "DELETE") return revokeDevice(env, workspace, device, parts[2]);
  }
  if (parts[0] === "servers") {
    if (parts.length === 1 && method === "GET") return listServers(env, workspace);
    if (parts.length === 1 && method === "POST") return createServer(req, env, workspace, device);
    const serverId = parts[1];
    if (parts.length === 2 && method === "GET") return getServerDetail(env, workspace, serverId);
    if (parts.length === 2 && method === "DELETE") return deleteServer(env, workspace, device, serverId);
    if (parts.length === 4 && parts[2] === "snapshots" && method === "GET") {
      return getSnapshot(env, workspace, serverId, parts[3]);
    }
    if (parts.length === 3 && parts[2] === "sync" && parts[3] === undefined) {
      // handled below
    }
    if (parts.length === 4 && parts[2] === "sync" && parts[3] === "prepare" && method === "POST") {
      return prepareSync(req, env, workspace, device, serverId);
    }
    if (parts.length === 4 && parts[2] === "snapshots" && parts[3] === "commit" && method === "POST") {
      return commitSnapshot(req, env, workspace, device, serverId);
    }
    if (parts.length === 3 && parts[2] === "lock" && method === "POST") {
      return acquireLock(req, env, workspace, device, serverId);
    }
    if (parts.length === 4 && parts[2] === "lock" && parts[3] === "renew" && method === "POST") {
      return renewLock(req, env, workspace, device, serverId);
    }
    if (parts.length === 4 && parts[2] === "lock" && parts[3] === "release" && method === "POST") {
      return releaseLock(req, env, workspace, device, serverId);
    }
  }
  if (parts[0] === "blobs" && parts[1]) {
    const hash = parts[1];
    if (method === "PUT") return putBlob(req, env, workspace, hash);
    if (method === "GET" || method === "HEAD") return getBlob(req, env, workspace, hash);
  }

  throw new HttpError(404, "not_found", "Endpoint not found");
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    try {
      return await handle(req, env);
    } catch (e) {
      return errorResponse(e);
    }
  },
} as ExportedHandler<Env>;
