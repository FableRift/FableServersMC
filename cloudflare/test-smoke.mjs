// End-to-end smoke test against a locally running `wrangler dev` instance.
// Usage: node test-smoke.mjs [baseUrl]
const BASE = (process.argv[2] || "http://127.0.0.1:8787").replace(/\/$/, "");
import crypto from "node:crypto";

let failures = 0;
function check(cond, label) {
  if (cond) console.log("  ok  -", label);
  else { failures++; console.error("  FAIL -", label); }
}
async function call(method, path, { token, body, raw, expect } = {}) {
  const headers = {};
  if (token) headers.Authorization = `Bearer ${token}`;
  let payload;
  if (raw !== undefined) { payload = raw; headers["Content-Type"] = "application/octet-stream"; }
  else if (body !== undefined) { payload = JSON.stringify(body); headers["Content-Type"] = "application/json"; }
  const res = await fetch(BASE + path, { method, headers, body: payload });
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = text; }
  if (expect && res.status !== expect) {
    console.error(`  unexpected ${res.status} for ${method} ${path}:`, data);
  }
  return { status: res.status, data };
}
const sha = (buf) => crypto.createHash("sha256").update(buf).digest("hex");

const health = await call("GET", "/health", { expect: 200 });
check(health.data?.ok === true, "health endpoint");

const created = await call("POST", "/workspaces", { body: { name: "Smoke Test", deviceName: "Fedora" }, expect: 201 });
check(!!created.data.deviceToken && created.data.workspace.inviteCode.length === 8, "create workspace returns token + invite code");
const tokenA = created.data.deviceToken;
const workspaceId = created.data.workspace.id;

const joined = await call("POST", "/workspaces/join", { body: { inviteCode: created.data.workspace.inviteCode.toLowerCase(), deviceName: "Windows" }, expect: 201 });
check(joined.data.workspace.id === workspaceId, "join workspace with invite code");
const tokenB = joined.data.deviceToken;
const deviceB = joined.data.device.id;

const unauth = await call("GET", "/me", { expect: 401 });
check(unauth.data?.error === "unauthorized", "auth required");

const me = await call("GET", "/me", { token: tokenA, expect: 200 });
check(me.data.devices.length === 2, "workspace lists both devices");

const srv = await call("POST", "/servers", { token: tokenA, body: { name: "SMP", loader: "paper", mcVersion: "1.21.4" }, expect: 201 });
const serverId = srv.data.server.id;
check(srv.data.server.headRevision === 0, "new cloud server at revision 0");

const fileA = Buffer.from("hello world\n");
const fileB = Buffer.from("binary-ish content 2");
const hashA = sha(fileA), hashB = sha(fileB);
const files = [
  { path: "world/level.dat", hash: hashA, size: fileA.length },
  { path: "server.properties", hash: hashB, size: fileB.length },
];

const prep = await call("POST", `/servers/${serverId}/sync/prepare`, { token: tokenA, body: { baseRevision: 0, files }, expect: 200 });
check(prep.data.missing.length === 2, "prepare reports missing blobs");

const badPut = await call("PUT", `/blobs/${hashA}`, { token: tokenA, raw: Buffer.from("wrong"), expect: 400 });
check(badPut.data?.error === "hash_mismatch", "blob upload verifies hash");

for (const [hash, buf] of [[hashA, fileA], [hashB, fileB]]) {
  const put = await call("PUT", `/blobs/${hash}`, { token: tokenA, raw: buf, expect: 200 });
  check(put.data.hash === hash && !put.data.existed, "blob uploaded");
}
const prep2 = await call("POST", `/servers/${serverId}/sync/prepare`, { token: tokenA, body: { baseRevision: 0, files }, expect: 200 });
check(prep2.data.missing.length === 0, "prepare sees uploaded blobs");

const commit = await call("POST", `/servers/${serverId}/snapshots/commit`, {
  token: tokenA,
  body: { baseRevision: 0, message: "Initial upload", files, meta: { name: "SMP", loader: "paper", mcVersion: "1.21.4", loaderVersion: "232" } },
  expect: 201,
});
check(commit.data.snapshot.revision === 1 && commit.data.headRevision === 1, "commit creates revision 1");

const head = await call("GET", `/servers/${serverId}/snapshots/head`, { token: tokenB, expect: 200 });
check(head.data.manifest.files.length === 2 && head.data.snapshot.revision === 1, "friend can read head manifest");

const blobGet = await fetch(`${BASE}/blobs/${hashA}`, { headers: { Authorization: `Bearer ${tokenB}` } });
check(blobGet.status === 200 && Buffer.from(await blobGet.arrayBuffer()).equals(fileA), "friend can download blob");

const stale = await call("POST", `/servers/${serverId}/sync/prepare`, { token: tokenB, body: { baseRevision: 0, files }, expect: 409 });
check(stale.data?.error === "conflict" && stale.data.headRevision === 1, "stale base revision is rejected with conflict");

const lockA = await call("POST", `/servers/${serverId}/lock`, { token: tokenA, body: { mode: "host", ttlSecs: 120 }, expect: 200 });
check(lockA.data.lock.deviceId === created.data.device.id, "device A acquires host lease");
const lockB = await call("POST", `/servers/${serverId}/lock`, { token: tokenB, body: { mode: "host", ttlSecs: 120 }, expect: 409 });
check(lockB.data?.error === "locked" && lockB.data.lock.deviceName === "Fedora", "device B is blocked while hosted by A");

const lockMode = await call("POST", `/servers/${serverId}/lock`, { token: tokenA, body: { mode: "edit", ttlSecs: 120 }, expect: 409 });
check(lockMode.data?.error === "lock_mode", "host lock cannot be switched to edit lock");

const renewB = await call("POST", `/servers/${serverId}/lock/renew`, { token: tokenB, body: { mode: "host", ttlSecs: 120 }, expect: 409 });
check(renewB.data?.error === "lock_lost", "non-owner cannot renew lock");

const renewA = await call("POST", `/servers/${serverId}/lock/renew`, { token: tokenA, body: { mode: "host", ttlSecs: 120 }, expect: 200 });
check(renewA.data.lock.deviceId === created.data.device.id && renewA.data.headRevision === 1, "owner renews lease and sees head");

const revokeNo = await call("DELETE", `/workspace/devices/${deviceB}`, { token: tokenB, expect: 403 });
check(revokeNo.data?.error === "forbidden", "member cannot revoke devices");

const releaseWrong = await call("POST", `/servers/${serverId}/lock/release`, { token: tokenB, body: { mode: "host" }, expect: 200 });
check(releaseWrong.data.released === false, "non-owner release is a no-op");
const releaseA = await call("POST", `/servers/${serverId}/lock/release`, { token: tokenA, body: { mode: "host" }, expect: 200 });
check(releaseA.data.released === true, "owner releases lease");

// Device B commits revision 2 on top of rev 1, then A's stale base is rejected.
const fileC = Buffer.from("updated world data");
const hashC = sha(fileC);
await call("PUT", `/blobs/${hashC}`, { token: tokenB, raw: fileC, expect: 200 });
const files2 = [{ path: "world/level.dat", hash: hashC, size: fileC.length }, files[1]];
await call("POST", `/servers/${serverId}/snapshots/commit`, { token: tokenB, body: { baseRevision: 1, message: "Friend played", files: files2 }, expect: 201 });
const conflictCommit = await call("POST", `/servers/${serverId}/snapshots/commit`, { token: tokenA, body: { baseRevision: 1, message: "Stale", files }, expect: 409 });
check(conflictCommit.data?.error === "conflict" && conflictCommit.data.headRevision === 2, "commit from stale base is rejected");

const editLock = await call("POST", `/servers/${serverId}/lock`, { token: tokenA, body: { mode: "edit", ttlSecs: 600 }, expect: 200 });
check(editLock.data.lock.mode === "edit", "edit lock acquired for singleplayer checkout");
const hostWhileEdit = await call("POST", `/servers/${serverId}/lock`, { token: tokenB, body: { mode: "host", ttlSecs: 60 }, expect: 409 });
check(hostWhileEdit.data?.error === "locked", "hosting blocked while friend has singleplayer checkout");
await call("POST", `/servers/${serverId}/lock/release`, { token: tokenA, body: { mode: "edit" }, expect: 200 });

const rotate = await call("POST", "/workspace/invite/rotate", { token: tokenB, expect: 403 });
check(rotate.data?.error === "forbidden", "member cannot rotate invite code");
const rotated = await call("POST", "/workspace/invite/rotate", { token: tokenA, expect: 200 });
check(rotated.data.workspace.inviteCode !== created.data.workspace.inviteCode, "admin can rotate invite code");
const oldInvite = await call("POST", "/workspaces/join", { body: { inviteCode: created.data.workspace.inviteCode, deviceName: "Stranger" }, expect: 404 });
check(oldInvite.data?.error === "bad_invite", "old invite code stops working");

const revoke = await call("DELETE", `/workspace/devices/${deviceB}`, { token: tokenA, expect: 200 });
check(revoke.data.revoked === true, "admin revokes device B");
const revokedCall = await call("GET", "/me", { token: tokenB, expect: 401 });
check(revokedCall.data?.error === "unauthorized", "revoked device token no longer works");

const detail = await call("GET", `/servers/${serverId}`, { token: tokenA, expect: 200 });
check(detail.data.snapshots.length === 2 && detail.data.snapshots[0].revision === 2, "server detail lists snapshot history");

const del = await call("DELETE", `/servers/${serverId}`, { token: tokenA, expect: 200 });
check(del.data.deleted === true, "admin deletes cloud server");

if (failures) { console.error(`\n${failures} check(s) failed`); process.exit(1); }
console.log("\nAll cloud smoke checks passed.");
