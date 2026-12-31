// In-browser demo backend. Only used when the app runs outside Tauri (plain `npm run dev`).
// Real installations use the Rust backend through `invoke`.

const listeners = new Map();
function emit(name, payload) {
  for (const cb of listeners.get(name) || []) {
    try {
      cb(payload);
    } catch (e) {
      console.error(e);
    }
  }
}
export function mockListen(name, handler) {
  if (!listeners.has(name)) listeners.set(name, new Set());
  listeners.get(name).add(handler);
  return () => listeners.get(name)?.delete(handler);
}

const nowSec = () => Math.floor(Date.now() / 1000);
const nowIso = () => new Date().toISOString();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const uid = () => (crypto.randomUUID ? crypto.randomUUID() : `id-${Date.now()}-${Math.random().toString(16).slice(2)}`);
const BASENAME = (p) => String(p || "").replace(/\\/g, "/").split("/").filter(Boolean).pop() || "file";
const fail = (message) => {
  throw new Error(message);
};

const MOCK_DATA = "/home/demo/.local/share/fable-servers";
const JAVA = [
  { path: "/usr/lib/jvm/java-25-openjdk/bin/java", version: "25.0.5", major: 25, vendor: "OpenJDK", arch: "x86_64" },
  { path: "/usr/lib/jvm/java-21-temurin-jdk/bin/java", version: "21.0.5", major: 21, vendor: "Eclipse Temurin", arch: "x86_64" },
  { path: "/usr/lib/jvm/java-17-temurin-jdk/bin/java", version: "17.0.13", major: 17, vendor: "Eclipse Temurin", arch: "x86_64" },
];

const meta = {
  appName: "Fable Servers",
  version: "0.1.0",
  os: "linux",
  arch: "x86_64",
  dataDir: MOCK_DATA,
  serversDir: `${MOCK_DATA}/servers`,
  java: JAVA,
  totalMemoryMb: 32000,
  localIp: "192.168.1.42",
  defaultPort: 25565,
  demoMode: true,
  databaseEngine: "SQLite",
  databasePath: `${MOCK_DATA}/fable.db`,
};

const SERVERS = [
  {
    id: "survival-smp",
    name: "Survival SMP",
    loader: "paper",
    loaderVersion: "232",
    mcVersion: "1.21.4",
    javaPath: JAVA[1].path,
    javaMajor: 21,
    memoryMinMb: 2048,
    memoryMaxMb: 4096,
    port: 25565,
    eulaAccepted: true,
    jvmArgs: "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+AlwaysPreTouch",
    jarFile: "server.jar",
    launchKind: "jar",
    modpack: null,
    createdAt: "2026-11-02T18:24:00Z",
    lastStartedAt: nowIso(),
    autoStart: false,
    autoRestart: true,
    autoRestartDelaySecs: 10,
    notes: "Community survival world. Weekly backups on Sunday nights.",
  },
  {
    id: "create-above-beyond",
    name: "Create: Above & Beyond",
    loader: "neoforge",
    loaderVersion: "21.1.200",
    mcVersion: "1.21.1",
    javaPath: JAVA[1].path,
    javaMajor: 21,
    memoryMinMb: 4096,
    memoryMaxMb: 6144,
    port: 25566,
    eulaAccepted: true,
    jvmArgs: "",
    jarFile: "run.sh",
    launchKind: "run_script",
    modpack: { projectId: "create-above-and-beyond", versionId: "demo", title: "Create: Above & Beyond", versionNumber: "1.4.2", iconUrl: null },
    createdAt: "2026-11-18T09:10:00Z",
    lastStartedAt: "2026-12-21T20:05:00Z",
    autoStart: false,
    autoRestart: false,
    autoRestartDelaySecs: 15,
    notes: "Tech modpack for friends. Needs 6 GB RAM.",
  },
  {
    id: "vanilla-snapshot",
    name: "Vanilla 26.4.1",
    loader: "vanilla",
    loaderVersion: "26.4.1",
    mcVersion: "26.4.1",
    javaPath: JAVA[0].path,
    javaMajor: 25,
    memoryMinMb: 2048,
    memoryMaxMb: 2048,
    port: 25567,
    eulaAccepted: true,
    jvmArgs: "",
    jarFile: "server.jar",
    launchKind: "jar",
    modpack: null,
    createdAt: "2026-12-20T14:30:00Z",
    lastStartedAt: null,
    autoStart: false,
    autoRestart: false,
    autoRestartDelaySecs: 10,
    notes: "Fresh vanilla world to test the newest release.",
  },
];

const runtimes = {};
const logs = {};
const vfs = {}; // serverId -> { files: { "rel/path": contentOrSize }, dirs: Set-like array }
const content = {};
const backups = {};
const tasks = {};
const statsHistory = {};

// ---------------- Fable Cloud demo state ----------------
let cloudAccount = null;
let cloudDevices = [];
let cloudServers = [];
let cloudLinks = [];
let cloudSeq = 1;
const MOCK_SAVES = ["/home/demo/.minecraft/saves", "/home/demo/.local/share/PrismLauncher/instances/Modded/minecraft/saves"];

function cloudAccountView() {
  if (!cloudAccount) return null;
  const { deviceToken, ...view } = cloudAccount;
  return { ...view };
}
function cloudLinkView(l) {
  return { ...l };
}
function cloudServerView(s) {
  return { ...s, latestSnapshot: s.latestSnapshot ? { ...s.latestSnapshot } : null, lock: s.lock ? { ...s.lock } : null };
}
function cloudEmitChanged() {
  emit("cloud-changed", {});
}
async function cloudPhase(serverId, cloudServerId, operation, phase, message, done = 0, total = 0, bytesDone = 0, bytesTotal = 0, delay = 90) {
  emit("cloud-progress", { serverId, cloudServerId, operation, phase, message, done, total, bytesDone, bytesTotal });
  if (delay) await sleep(delay);
}
function seedCloudDemo() {
  if (cloudServers.length) return;
  const created = nowSec() - 86400 * 5;
  cloudServers = [
    {
      id: "cloud-smp", name: "Survival SMP", loader: "paper", loaderVersion: "232", mcVersion: "1.21.4",
      headRevision: 4, currentSnapshotId: "snap-smp-4", createdBy: "dev-this", createdAt: created, updatedAt: nowSec() - 5400,
      snapshotCount: 4, lock: null,
      latestSnapshot: { id: "snap-smp-4", revision: 4, message: "Changes from Fedora PC", sizeBytes: 486539264, fileCount: 2148, createdBy: "dev-this", createdByName: "Fedora PC", createdAt: nowSec() - 5400, baseRevision: 3 },
    },
    {
      id: "cloud-create", name: "Skyblock Together", loader: "paper", loaderVersion: "232", mcVersion: "1.21.4",
      headRevision: 2, currentSnapshotId: "snap-sky-2", createdBy: "dev-friend", createdAt: created - 86400, updatedAt: nowSec() - 86400 * 2,
      snapshotCount: 2, lock: null,
      latestSnapshot: { id: "snap-sky-2", revision: 2, message: "Initial upload from Windows-Friend", sizeBytes: 15854464, fileCount: 128, createdBy: "dev-friend", createdByName: "Windows-Friend", createdAt: nowSec() - 86400 * 2, baseRevision: 1 },
    },
  ];
  if (SERVERS.some((s) => s.id === "survival-smp")) {
    cloudLinks = [{
      serverId: "survival-smp", cloudServerId: "cloud-smp", cloudName: "Survival SMP", baseRevision: 4, state: "synced",
      lastSyncAt: nowIso(), lastError: null, checkoutPath: null, checkoutLevelName: null, checkoutAt: null, createdAt: nowIso(),
    }];
  }
}

function seedVfs(id, files, dirs = []) {
  vfs[id] = { files: { ...files }, dirs: [...dirs] };
}
function seedLogs(id, lines) {
  logs[id] = lines.map((line, i) => ({ ts: nowSec() - (lines.length - i) * 2, line, stream: line.startsWith(">") ? "command" : "stdout" }));
}
function basicProperties(cfg) {
  return [
    "#Minecraft server properties",
    `server-port=${cfg.port}`,
    "server-ip=",
    "max-players=20",
    "view-distance=10",
    "simulation-distance=10",
    "motd=" + cfg.name,
    "difficulty=normal",
    "gamemode=survival",
    "force-gamemode=false",
    "hardcore=false",
    "pvp=true",
    "allow-nether=true",
    "allow-flight=false",
    "spawn-monsters=true",
    "spawn-animals=true",
    "spawn-npcs=true",
    "generate-structures=true",
    "level-name=world",
    "level-seed=",
    "level-type=minecraft:normal",
    "spawn-protection=16",
    "enable-command-block=false",
    "op-permission-level=4",
    "function-permission-level=2",
    "player-idle-timeout=0",
    "white-list=true",
    "enforce-whitelist=false",
    "online-mode=true",
    "network-compression-threshold=256",
    "enable-status=true",
    "enable-query=false",
    "enable-rcon=false",
    "rcon.port=25575",
    "rcon.password=",
    "log-ips=true",
    "",
  ].join("\n");
}

function initData() {
  // Runtimes
  runtimes["survival-smp"] = { status: "running", pid: 4251, startedAt: nowSec() - 5412, players: ["Alex", "Steve"], exitCode: null };
  runtimes["create-above-beyond"] = { status: "stopped", pid: null, startedAt: null, players: [], exitCode: 0 };
  runtimes["vanilla-snapshot"] = { status: "stopped", pid: null, startedAt: null, players: [], exitCode: null };

  // Logs
  seedLogs("survival-smp", [
    "[18:02:11] [Server thread/INFO]: Starting minecraft server version 1.21.4",
    "[18:02:11] [Server thread/INFO]: Loading properties",
    "[18:02:11] [Server thread/INFO]: Default game type: SURVIVAL",
    "[18:02:12] [Server thread/INFO]: Starting Minecraft server on *:25565",
    "[18:02:12] [Server thread/INFO]: Preparing level \"world\"",
    "[18:02:14] [Server thread/INFO]: Preparing spawn area: 64%",
    "[18:02:15] [Server thread/INFO]: Done (4.128s)! For help, type \"help\"",
    "[18:03:02] [Server thread/INFO]: Alex joined the game",
    "[18:03:05] [Server thread/INFO]: Steve joined the game",
    "[18:03:09] [Server thread/INFO]: <Alex> anyone up for building a village hall?",
    "[18:03:16] [Server thread/INFO]: <Steve> on my way, bringing oak wood",
    "[18:04:40] [Server thread/INFO]: Alex has made the advancement [Acquire Hardware]",
    "[18:07:22] [Server thread/INFO]: <Alex> found a lush cave under the hill at -240, 63",
    "[18:10:01] [Server thread/INFO]: Steve has made the advancement [Isn't It Iron Pick]",
  ]);
  seedLogs("create-above-beyond", [
    "[20:05:10] [main/INFO]: ModLauncher running: args [--launchTarget, forgeserver, --fml.neoForgeVersion, 21.1.200]",
    "[20:05:11] [main/INFO]: Loading 84 mods",
    "[20:05:14] [main/INFO]: Done (18.442s)! For help, type \"help\"",
    "[20:06:02] [Server thread/INFO]: Emma joined the game",
    "[20:11:47] [Server thread/INFO]: Emma lost connection: Disconnected",
    "[20:12:00] [Server thread/INFO]: Stopping the server",
  ]);
  seedLogs("vanilla-snapshot", []);

  // Survival SMP files
  seedVfs(
    "survival-smp",
    {
      "eula.txt": "eula=true\n",
      "server.properties": basicProperties(SERVERS[0]),
      "whitelist.json": JSON.stringify([{ uuid: "5f3c2a1e-8a4b-4b5c-9d21-0a1b2c3d4e5f", name: "Alex" }, { uuid: "7a9d8c7b-6e5f-4a3b-8c2d-1e0f2a3b4c5d", name: "Steve" }, { uuid: "9b8a7c6d-5e4f-4a3b-9c2d-1e0f2a3b4c5d", name: "Emma" }], null, 2),
      "ops.json": JSON.stringify([{ uuid: "5f3c2a1e-8a4b-4b5c-9d21-0a1b2c3d4e5f", name: "Alex", level: 4, bypassesPlayerLimit: false, by: "Server", created: "2026-11-02T18:30:00Z" }], null, 2),
      "banned-players.json": "[]\n",
      "banned-ips.json": "[]\n",
      "logs/latest.log": logs["survival-smp"].map((l) => l.line).join("\n") + "\n",
      "plugins/essentialsx-2.21.0.jar": { size: 2245120 },
      "plugins/luckperms-5.4.130.jar": { size: 1412600 },
      "plugins/worldedit-bukkit-7.3.6.jar": { size: 5820000 },
      "plugins/config/essentialsx/config.yml": "home:\n  teleport-delay: 3\n  max-homes: 5\nwarps: true\n",
      "config/paper-global.yml": "chunk-loading:\n  autoconfig-send-distance: true\n  max-concurrent-sends: 2\nmisc:\n  max-joins-per-tick: 5\n",
      "world/level.dat": { size: 184422 },
      "world/region/r.0.0.mca": { size: 8744112 },
      "world/region/r.-1.0.mca": { size: 6422110 },
      "world/datapacks/veinminer-datapack.zip": { size: 184320 },
      "world/playerdata/5f3c2a1e-8a4b-4b5c-9d21-0a1b2c3d4e5f.dat": { size: 42112 },
      "server.jar": { size: 51437498 },
      "README.txt": "Survival SMP\n============\nPaper 1.21.4\n\nAdmins: Alex\nBackups run every night at 04:00.\n",
    },
    ["plugins", "plugins/config", "plugins/config/essentialsx", "config", "world", "world/region", "world/datapacks", "world/playerdata", "logs"]
  );
  content["survival-smp"] = [
    { filename: "essentialsx-2.21.0.jar", relPath: "plugins/essentialsx-2.21.0.jar", title: "EssentialsX", projectId: "essentialsx", versionId: "essx-2210", versionNumber: "2.21.0", projectType: "plugin", category: "plugin", enabled: true, size: 2245120, iconUrl: null, tracked: true, installedAt: "2026-11-02T18:26:00Z" },
    { filename: "luckperms-5.4.130.jar", relPath: "plugins/luckperms-5.4.130.jar", title: "LuckPerms", projectId: "luckperms", versionId: "lp-54130", versionNumber: "5.4.130", projectType: "plugin", category: "plugin", enabled: true, size: 1412600, iconUrl: null, tracked: true, installedAt: "2026-11-02T18:27:00Z" },
    { filename: "worldedit-bukkit-7.3.6.jar", relPath: "plugins/worldedit-bukkit-7.3.6.jar", title: "WorldEdit", projectId: "worldedit", versionId: "we-736", versionNumber: "7.3.6", projectType: "plugin", category: "plugin", enabled: true, size: 5820000, iconUrl: null, tracked: true, installedAt: "2026-11-10T12:04:00Z" },
  ];

  // Modded server files
  seedVfs(
    "create-above-beyond",
    {
      "eula.txt": "eula=true\n",
      "server.properties": basicProperties(SERVERS[1]),
      "logs/latest.log": logs["create-above-beyond"].map((l) => l.line).join("\n") + "\n",
      "run.sh": "#!/usr/bin/env bash\njava @user_jvm_args.txt @libraries/net/neoforged/neoforge/21.1.200/unix_args.txt \"$@\"\n",
      "user_jvm_args.txt": "-Xms4096M\n-Xmx6144M\n",
      "ops.json": "[]\n",
      "whitelist.json": "[]\n",
      "mods/create-1.21.1-6.0.6.jar": { size: 14822110 },
      "mods/jei-1.21.1-neoforge-19.21.0.247.jar": { size: 1283410 },
      "mods/journeymap-1.21.1-5.10.3-neoforge.jar": { size: 5310220 },
      "mods/ferritecore-7.0.2-neoforge.jar": { size: 184320 },
      "mods/simplyswords-1.21.1-1.4.0.jar": { size: 1022110 },
      "config/create-common.toml": "[kinetics]\nmaxBeltLength = 20\nstressUnit = 1.0\n",
      "scripts/startup.js": "// KubeJS startup script\nconsole.info('Welcome to Create: Above & Beyond!');\n",
      "world/level.dat": { size: 210334 },
    },
    ["mods", "config", "scripts", "world", "logs"]
  );
  content["create-above-beyond"] = [
    { filename: "create-1.21.1-6.0.6.jar", relPath: "mods/create-1.21.1-6.0.6.jar", title: "Create", projectId: "create", versionId: "create-606", versionNumber: "6.0.6", projectType: "mod", category: "mod", enabled: true, size: 14822110, iconUrl: null, tracked: true, installedAt: "2026-11-18T09:22:00Z" },
    { filename: "jei-1.21.1-neoforge-19.21.0.247.jar", relPath: "mods/jei-1.21.1-neoforge-19.21.0.247.jar", title: "Just Enough Items (JEI)", projectId: "jei", versionId: "jei-1921", versionNumber: "19.21.0.247", projectType: "mod", category: "mod", enabled: true, size: 1283410, iconUrl: null, tracked: true, installedAt: "2026-11-18T09:22:10Z" },
    { filename: "journeymap-1.21.1-5.10.3-neoforge.jar", relPath: "mods/journeymap-1.21.1-5.10.3-neoforge.jar", title: "JourneyMap", projectId: "journeymap", versionId: "jm-5103", versionNumber: "5.10.3", projectType: "mod", category: "mod", enabled: true, size: 5310220, iconUrl: null, tracked: true, installedAt: "2026-11-18T09:22:20Z" },
    { filename: "ferritecore-7.0.2-neoforge.jar", relPath: "mods/ferritecore-7.0.2-neoforge.jar", title: "FerriteCore", projectId: "ferrite-core", versionId: "fc-702", versionNumber: "7.0.2", projectType: "mod", category: "mod", enabled: true, size: 184320, iconUrl: null, tracked: true, installedAt: "2026-11-18T09:22:30Z" },
    { filename: "simplyswords-1.21.1-1.4.0.jar", relPath: "mods/simplyswords-1.21.1-1.4.0.jar", title: "Simply Swords", projectId: "simply-swords", versionId: "ss-140", versionNumber: "1.4.0", projectType: "mod", category: "mod", enabled: false, size: 1022110, iconUrl: null, tracked: true, installedAt: "2026-11-19T16:02:00Z" },
  ];

  // Vanilla files
  seedVfs(
    "vanilla-snapshot",
    {
      "eula.txt": "eula=true\n",
      "server.properties": basicProperties(SERVERS[2]),
      "logs/latest.log": "",
      "server.jar": { size: 51220480 },
      "world/level.dat": { size: 162240 },
      "world/region/r.0.0.mca": { size: 3322110 },
      "whitelist.json": "[]\n",
      "ops.json": "[]\n",
      "banned-players.json": "[]\n",
      "banned-ips.json": "[]\n",
    },
    ["world", "world/region", "logs"]
  );
  content["vanilla-snapshot"] = [];

  // Backups
  backups["survival-smp"] = [
    { id: "20261222-040012-a1b2", name: "Nightly backup", filename: "20261222-040012-a1b2.zip", size: 48318422, createdAt: "2026-12-22T04:01:24Z", entries: 642, includes: ["config", "mods", "ops.json", "plugins", "server.properties", "whitelist.json", "world"] },
    { id: "20261215-040006-c3d4", name: "Before WorldEdit install", filename: "20261215-040006-c3d4.zip", size: 41220110, createdAt: "2026-12-15T04:01:10Z", entries: 601, includes: ["config", "ops.json", "plugins", "server.properties", "whitelist.json", "world"] },
    { id: "20261208-040003-e5f6", name: "Weekly snapshot", filename: "20261208-040003-e5f6.zip", size: 38922104, createdAt: "2026-12-08T04:00:50Z", entries: 588, includes: ["config", "ops.json", "plugins", "server.properties", "whitelist.json", "world"] },
  ];
  backups["create-above-beyond"] = [
    { id: "20261221-230011-77aa", name: "Before mod update", filename: "20261221-230011-77aa.zip", size: 128441223, createdAt: "2026-12-21T23:01:44Z", entries: 1221, includes: ["config", "mods", "ops.json", "scripts", "server.properties", "world"] },
  ];
  backups["vanilla-snapshot"] = [];

  // Tasks
  tasks["survival-smp"] = [
    { id: "task-nightly", name: "Nightly backup", action: "backup", value: "", schedule: "daily", intervalMinutes: 360, time: "04:00", enabled: true, nextRun: nextDaily(4, 0), lastRun: nowSec() - 16 * 3600, lastResult: "Backup created (Nightly backup)" },
    { id: "task-restart", name: "Midweek restart", action: "restart", value: "", schedule: "interval", intervalMinutes: 10080, time: "04:00", enabled: false, nextRun: nowSec() + 86400, lastRun: null, lastResult: null },
    { id: "task-broadcast", name: "Friendly reminder", action: "command", value: "say Remember to claim your builds with /claim!", schedule: "interval", intervalMinutes: 360, time: "04:00", enabled: true, nextRun: nowSec() + 3 * 3600, lastRun: nowSec() - 3 * 3600, lastResult: "Sent /say Remember to claim your builds with /claim!" },
  ];
  tasks["create-above-beyond"] = [];
  tasks["vanilla-snapshot"] = [];

  startLogSimulation();
}

function nextDaily(h, m) {
  const d = new Date();
  d.setHours(h, m, 0, 0);
  if (d.getTime() <= Date.now()) d.setDate(d.getDate() + 1);
  return Math.floor(d.getTime() / 1000);
}

const SIM_LINES = [
  "[Server thread/INFO]: Alex moved too quickly!",
  "[Server thread/INFO]: Saving the game (this may take a moment!)",
  "[Server thread/INFO]: Saved the game",
  "[Server thread/INFO]: Steve has made the advancement [Diamonds!]",
  "[Server thread/INFO]: <Steve> anyone have spare iron?",
  "[Server thread/INFO]: <Alex> check the chests at spawn",
  "[Server thread/INFO]: Emma joined the game",
  "[Server thread/INFO]: Emma left the game",
];

function startLogSimulation() {
  // Random ambient log lines make the console feel alive in the browser preview.
  setInterval(() => {
    for (const id of Object.keys(runtimes)) {
      const rt = runtimes[id];
      if (rt.status !== "running") continue;
      if (Math.random() > 0.6) continue;
      const line = `[${new Date().toLocaleTimeString("en-GB", { hour12: false })}] ` + SIM_LINES[Math.floor(Math.random() * SIM_LINES.length)];
      const entry = { ts: nowSec(), line, stream: "stdout" };
      (logs[id] ||= []).push(entry);
      if (logs[id].length > 500) logs[id].splice(0, logs[id].length - 400);
      emit("server-log", { serverId: id, entry });
    }
  }, 5200);
}

function pushLog(serverId, line, stream = "stdout") {
  const entry = { ts: nowSec(), line, stream };
  (logs[serverId] ||= []).push(entry);
  emit("server-log", { serverId, entry });
}

function emitStatus(serverId, status, exitCode = null) {
  emit("server-status", { serverId, status, exitCode });
}

function setStatus(serverId, status) {
  const rt = runtimes[serverId];
  if (!rt) return;
  rt.status = status;
  if (status === "running") {
    rt.pid = Math.floor(1000 + Math.random() * 8000);
    rt.startedAt = nowSec();
  }
  if (status === "stopped" || status === "crashed") {
    rt.pid = null;
    rt.startedAt = null;
    rt.players = [];
  }
}

async function mockStart(id) {
  const rt = runtimes[id];
  if (!rt) fail("Server not found");
  if (["starting", "running", "stopping"].includes(rt.status)) fail("Server is already running");
  const cfg = SERVERS.find((s) => s.id === id);
  const link = cloudLinks.find((l) => l.serverId === id);
  if (link) {
    if (!cloudAccount) fail("Fable Cloud isn't connected on this PC. Open Cloud sync and reconnect before hosting this server.");
    if (link.state === "conflict") fail("This server changed both on this PC and in the cloud. Open Cloud sync and resolve the conflict before starting.");
    if (link.state === "checked_out") fail("You have an active singleplayer checkout on this server. Check it in or cancel it before hosting.");
    const remote = cloudServers.find((s) => s.id === link.cloudServerId);
    if (remote?.lock && remote.lock.deviceId !== cloudAccount.deviceId) fail(`Server is locked by ${remote.lock.deviceName} (${remote.lock.mode})`);
    if (remote) remote.lock = { serverId: remote.id, deviceId: cloudAccount.deviceId, deviceName: cloudAccount.deviceName, mode: "host", acquiredAt: nowSec(), expiresAt: nowSec() + 180 };
    link.state = "synced";
    link.lastError = null;
    link.lastSyncAt = nowIso();
    cloudEmitChanged();
  }
  setStatus(id, "starting");
  rt.players = [];
  logs[id] = [];
  emitStatus(id, "starting");
  pushLog(id, `Starting ${cfg.name} — ${cfg.loader} ${cfg.mcVersion} with Java ${cfg.javaMajor || 21} (${cfg.memoryMaxMb} MB RAM)`, "system");
  pushLog(id, `[Server thread/INFO]: Starting minecraft server version ${cfg.mcVersion}`);
  await sleep(700);
  if (runtimes[id].status !== "starting") return;
  pushLog(id, "[Server thread/INFO]: Preparing level \"world\"");
  await sleep(650);
  if (runtimes[id].status !== "starting") return;
  pushLog(id, "[Server thread/INFO]: Done (2.314s)! For help, type \"help\"");
  setStatus(id, "running");
  cfg.lastStartedAt = nowIso();
  emitStatus(id, "running");
}

function finalizeCloudStop(id) {
  const link = cloudLinks.find((l) => l.serverId === id);
  if (link && cloudAccount && link.state !== "checked_out") {
    const remote = cloudServers.find((s) => s.id === link.cloudServerId);
    if (remote) {
      const prev = remote.latestSnapshot || { sizeBytes: 12345678, fileCount: 120 };
      remote.headRevision = link.baseRevision + 1;
      remote.updatedAt = nowSec();
      remote.latestSnapshot = {
        id: uid(), revision: remote.headRevision, message: `Changes from ${cloudAccount.deviceName}`,
        sizeBytes: prev.sizeBytes, fileCount: prev.fileCount, createdBy: cloudAccount.deviceId,
        createdByName: cloudAccount.deviceName, createdAt: nowSec(), baseRevision: link.baseRevision,
      };
      remote.lock = null;
      link.baseRevision = remote.headRevision;
    }
    link.state = "synced";
    link.lastError = null;
    link.lastSyncAt = nowIso();
    emit("cloud-progress", { serverId: id, cloudServerId: link.cloudServerId, operation: "sync", phase: "done", message: `Saved cloud revision ${link.baseRevision}`, done: 0, total: 0, bytesDone: 0, bytesTotal: 0 });
    cloudEmitChanged();
  }
}

async function mockStop(id) {
  const rt = runtimes[id];
  if (!rt || !["running", "starting"].includes(rt.status)) fail("Server is not running");
  if (rt.status === "stopping") fail("Server is already stopping");
  setStatus(id, "stopping");
  if (rt.status === "starting") rt.stopRequested = true;
  emitStatus(id, "stopping");
  await sleep(800);
  if (runtimes[id].status === "stopping") {
    pushLog(id, "[Server thread/INFO]: Stopping the server");
    await sleep(250);
    setStatus(id, "stopped");
    emitStatus(id, "stopped", 0);
    finalizeCloudStop(id);
  }
}

function runtimeView(id) {
  const rt = runtimes[id] || { status: "stopped", pid: null, startedAt: null, players: [], exitCode: null };
  return {
    serverId: id,
    status: rt.status,
    pid: rt.pid,
    startedAt: rt.startedAt,
    uptimeSecs: rt.startedAt ? Math.max(0, nowSec() - rt.startedAt) : 0,
    players: rt.players || [],
    exitCode: rt.exitCode ?? null,
  };
}

// ---------------- VFS helpers ----------------

function normPath(p) {
  return String(p || "").replace(/\\/g, "/").split("/").filter((x) => x && x !== ".").join("/");
}
function parentPath(p) {
  const n = normPath(p);
  const i = n.lastIndexOf("/");
  return i === -1 ? "" : n.slice(0, i);
}
function joinPath(a, b) {
  const x = normPath(a);
  const y = normPath(b);
  return x ? `${x}/${y}` : y;
}
function vfsList(id, relDir) {
  const fs = vfs[id];
  if (!fs) fail("Server folder not found");
  const dir = normPath(relDir);
  if (dir && !fs.dirs.includes(dir) && !Object.keys(fs.files).some((f) => f.startsWith(dir + "/"))) fail("Folder not found");
  const entries = new Map();
  for (const d of fs.dirs) {
    if (d === dir) continue;
    if (dir === "" ? !d.includes("/") : d.startsWith(dir + "/") && !d.slice(dir.length + 1).includes("/")) {
      const name = BASENAME(d);
      entries.set(name, { name, path: d, isDir: true, isSymlink: false, size: 0, modified: nowSec() - 86400 * 3 });
    }
  }
  for (const [f, val] of Object.entries(fs.files)) {
    if (dir === "" ? !f.includes("/") : f.startsWith(dir + "/") && !f.slice(dir.length + 1).includes("/")) {
      const name = BASENAME(f);
      const size = typeof val === "string" ? new Blob([val]).size : val.size || 0;
      entries.set(name, { name, path: f, isDir: false, isSymlink: false, size, modified: nowSec() - 3600 * (1 + (name.length % 40)) });
    }
  }
  return Array.from(entries.values()).sort((a, b) => (a.isDir === b.isDir ? a.name.localeCompare(b.name) : a.isDir ? -1 : 1));
}
function vfsWrite(id, rel, content) {
  const fs = vfs[id];
  const p = normPath(rel);
  // create parent dirs
  let parts = p.split("/");
  parts.pop();
  let acc = "";
  for (const part of parts) {
    acc = acc ? `${acc}/${part}` : part;
    if (!fs.dirs.includes(acc)) fs.dirs.push(acc);
  }
  fs.files[p] = content;
}
function vfsRemove(id, rel) {
  const fs = vfs[id];
  const p = normPath(rel);
  let removed = false;
  for (const f of Object.keys(fs.files)) {
    if (f === p || f.startsWith(p + "/")) {
      delete fs.files[f];
      removed = true;
    }
  }
  fs.dirs = fs.dirs.filter((d) => !(d === p || d.startsWith(p + "/")));
  return removed;
}
function asText(id, rel) {
  const fs = vfs[id];
  const val = fs?.files[normPath(rel)];
  if (val === undefined) fail(`File not found: ${rel}`);
  if (typeof val !== "string") fail("This looks like a binary file and cannot be edited as text");
  return val;
}

// ---------------- Modrinth helpers ----------------

function mapHit(h) {
  return {
    projectId: h.project_id,
    slug: h.slug,
    title: h.title,
    description: h.description,
    author: h.author,
    iconUrl: h.icon_url,
    downloads: h.downloads,
    follows: h.follows,
    projectType: h.project_type,
    categories: h.categories || [],
    displayCategories: h.display_categories || [],
    versions: h.versions || [],
    dateUpdated: h.date_modified,
    clientSide: h.client_side,
    serverSide: h.server_side,
    license: h.license,
  };
}
function mapVersion(v) {
  return {
    id: v.id,
    projectId: v.project_id,
    name: v.name,
    versionNumber: v.version_number,
    versionType: v.version_type,
    gameVersions: v.game_versions || [],
    loaders: v.loaders || [],
    datePublished: v.date_published,
    downloads: v.downloads || 0,
    changelog: v.changelog || null,
    dependencies: (v.dependencies || []).map((d) => ({ versionId: d.version_id, projectId: d.project_id, dependencyType: d.dependency_type, fileName: d.file_name })),
    files: (v.files || []).map((f) => ({ filename: f.filename, url: f.url, primary: !!f.primary, size: f.size || 0, hashes: f.hashes || {} })),
  };
}
async function mr(path) {
  let res;
  try {
    res = await fetch(`https://api.modrinth.com/v2${path}`);
  } catch (e) {
    fail("Could not reach Modrinth. Check your internet connection.");
  }
  if (!res.ok) fail(`Modrinth request failed (${res.status})`);
  return res.json();
}
function mapProject(p) {
  return {
    id: p.id,
    slug: p.slug,
    title: p.title,
    description: p.description,
    body: p.body || "",
    iconUrl: p.icon_url,
    projectType: p.project_type,
    downloads: p.downloads,
    follows: p.followers,
    categories: p.categories || [],
    loaders: p.loaders || [],
    gameVersions: p.game_versions || [],
    clientSide: p.client_side,
    serverSide: p.server_side,
    license: p.license?.id || p.license?.name || "Unknown",
    sourceUrl: p.source_url,
    issuesUrl: p.issues_url,
    wikiUrl: p.wiki_url,
    discordUrl: p.discord_url,
    published: p.published,
    updated: p.updated,
    gallery: (p.gallery || []).map((g) => ({ url: g.url, featured: !!g.featured, title: g.title, description: g.description })),
  };
}
function compatFor(loader, type) {
  if (type === "mod") return { fabric: ["fabric"], quilt: ["quilt", "fabric"], forge: ["forge"], neoforge: ["neoforge"] }[loader] || [];
  if (type === "plugin") return { paper: ["paper", "spigot", "bukkit"], purpur: ["purpur", "paper", "spigot", "bukkit"], folia: ["folia"], velocity: ["velocity"], waterfall: ["waterfall", "bungeecord"], bungeecord: ["bungeecord"] }[loader] || [];
  return [];
}
function categoryDirFor(cfg, type) {
  if (type === "mod") return "mods";
  if (type === "plugin") return "plugins";
  if (type === "resourcepack") return "resourcepacks";
  if (type === "datapack") {
    const props = asText(cfg.id, "server.properties");
    const m = props.match(/^level-name=(.*)$/m);
    return `${(m?.[1] || "world").trim()}/datapacks`;
  }
  fail("Unsupported content type");
}

function makeItem(cfg, proj, ver, file) {
  const dir = categoryDirFor(cfg, proj.projectType);
  const filename = BASENAME(file.filename);
  const relPath = `${dir}/${filename}`;
  return {
    filename,
    relPath,
    title: proj.title,
    projectId: proj.id,
    versionId: ver.id,
    versionNumber: ver.versionNumber,
    projectType: proj.projectType,
    category: proj.projectType,
    enabled: true,
    size: file.size || Math.floor(500000 + Math.random() * 3000000),
    iconUrl: proj.iconUrl,
    tracked: true,
    installedAt: nowIso(),
  };
}


// ---------------- Launcher instance import (demo data) ----------------

function lmod(fileName, title, opts = {}) {
  return {
    fileName,
    title,
    version: opts.version ?? null,
    projectId: opts.projectId ?? null,
    versionId: opts.versionId ?? null,
    iconUrl: null,
    decision: opts.decision ?? "keep",
    remove: opts.remove ?? false,
    reason: opts.reason ?? "Server-compatible — Modrinth marks the server side as required; kept.",
    size: opts.size ?? 900000,
    verified: opts.verified ?? true,
    clientSide: opts.clientSide ?? "required",
    serverSide: opts.serverSide ?? "required",
    matchedBy: opts.matchedBy ?? "modrinth",
  };
}

const LAUNCHER_TEMPLATES = {
  "Create: Above & Beyond": {
    dirs: ["config", "defaultconfigs", "kubejs", "scripts"],
    mods: [
      lmod("create-1.20.1-0.5.2.f.jar", "Create", { version: "0.5.2.f", projectId: "create", versionId: "create-052", size: 14822110 }),
      lmod("jei-1.20.1-forge-15.2.0.27.jar", "Just Enough Items (JEI)", { version: "15.2.0.27", projectId: "jei", versionId: "jei-1520", size: 1283410, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("journeymap-1.20.1-5.9.7-forge.jar", "JourneyMap", { version: "5.9.7", projectId: "journeymap", versionId: "jm-597", size: 5310220, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("ferritecore-6.0.1-forge.jar", "FerriteCore", { version: "6.0.1", projectId: "ferrite-core", versionId: "fc-601", size: 184320, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("custom-server-tweaks-1.0.jar", "custom server tweaks", { version: "1.0", size: 118400, decision: "unverified", verified: false, matchedBy: "none", clientSide: null, serverSide: null, reason: "Not identified on Modrinth — kept to avoid removing something the server needs. You can exclude it manually if you know it is client-only." }),
      lmod("create-1.20.1-0.5.1.f.jar", "Create", { version: "0.5.1.f", projectId: "create", versionId: "create-051", size: 14780120, decision: "duplicate", remove: true, reason: "Duplicate of “Create” (create-1.20.1-0.5.2.f.jar) — only the newest copy of this mod is included." }),
      lmod("fabric-api-0.92.2+1.20.1.jar", "Fabric API", { version: "0.92.2+1.20.1", projectId: "fabric-api", versionId: "fapi-092", size: 2140110, decision: "wrong-loader", remove: true, clientSide: "required", serverSide: "required", reason: "This build is for fabric but the instance uses Forge. It would fail to load on the server." }),
      lmod("iris-forge-1.20.1-1.6.5.jar", "Iris Shaders", { version: "1.6.5", projectId: "iris", versionId: "iris-165", size: 2810220, decision: "client-only", remove: true, serverSide: "unsupported", clientSide: "required", reason: "Client-only mod — Modrinth marks its server side as unsupported. Removed so it can't crash or waste memory on a dedicated server." }),
      lmod("Rubidium-0.7.1-forge.jar", "Rubidium", { version: "0.7.1", projectId: "rubidium", versionId: "rub-071", size: 3310440, decision: "client-only", remove: true, serverSide: "unsupported", clientSide: "required", reason: "Client-only mod — Modrinth marks its server side as unsupported. Removed so it can't crash or waste memory on a dedicated server." }),
      lmod("EntityCulling-Forge-1.6.6.jar", "EntityCulling", { version: "1.6.6", size: 412300, decision: "client-only", remove: true, verified: false, matchedBy: "filename", clientSide: null, serverSide: null, reason: "Known client-only mod (matched “entityculling” in its filename). Not found on Modrinth for verification." }),
    ],
  },
  "Fabulously Optimized": {
    dirs: ["config"],
    mods: [
      lmod("fabric-api-0.119.2+1.21.4.jar", "Fabric API", { version: "0.119.2+1.21.4", projectId: "fabric-api", versionId: "fapi-0119", size: 2214300 }),
      lmod("fabric-language-kotlin-1.13.2+kotlin.2.1.10.jar", "Fabric Language Kotlin", { version: "1.13.2+kotlin.2.1.10", projectId: "fabric-language-kotlin", versionId: "flk-1132", size: 6310220 }),
      lmod("lithium-fabric-0.14.3+mc1.21.4.jar", "Lithium", { version: "0.14.3+mc1.21.4", projectId: "lithium", versionId: "lith-0143", size: 712300, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("ferritecore-7.0.2-fabric.jar", "FerriteCore", { version: "7.0.2", projectId: "ferrite-core", versionId: "fc-702", size: 186400, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("sodium-fabric-0.6.13+mc1.21.4.jar", "Sodium", { version: "0.6.13+mc1.21.4", projectId: "sodium", versionId: "sodium-0613", size: 2312000, decision: "client-only", remove: true, serverSide: "unsupported", reason: "Client-only mod — Modrinth marks its server side as unsupported. Removed so it can't crash or waste memory on a dedicated server." }),
      lmod("iris-fabric-1.8.8+mc1.21.4.jar", "Iris Shaders", { version: "1.8.8+mc1.21.4", projectId: "iris", versionId: "iris-188", size: 2922000, decision: "client-only", remove: true, serverSide: "unsupported", reason: "Client-only mod — Modrinth marks its server side as unsupported. Removed so it can't crash or waste memory on a dedicated server." }),
      lmod("modmenu-11.0.3.jar", "Mod Menu", { version: "11.0.3", projectId: "modmenu", versionId: "modmenu-11", size: 612300, decision: "client-only", remove: true, serverSide: "unsupported", clientSide: "required", reason: "Client-only mod — Modrinth marks its server side as unsupported. Removed so it can't crash or waste memory on a dedicated server." }),
      lmod("immediatelyfast-fabric-1.3.4+1.21.4.jar", "ImmediatelyFast", { version: "1.3.4+1.21.4", projectId: "immediatelyfast", versionId: "if-134", size: 512300, decision: "client-only", remove: true, serverSide: "unsupported", reason: "Client-only mod — Modrinth marks its server side as unsupported. Removed so it can't crash or waste memory on a dedicated server." }),
      lmod("continuity-3.0.0+1.21.4.jar", "Continuity", { version: "3.0.0+1.21.4", size: 388200, decision: "client-only", remove: true, verified: false, matchedBy: "filename", clientSide: null, serverSide: null, reason: "Known client-only mod (matched “continuity” in its filename). Not found on Modrinth for verification." }),
      lmod("EntityCulling-Fabric-1.7.4.jar", "EntityCulling", { version: "1.7.4", size: 421300, decision: "client-only", remove: true, verified: false, matchedBy: "filename", clientSide: null, serverSide: null, reason: "Known client-only mod (matched “entityculling” in its filename). Not found on Modrinth for verification." }),
    ],
  },
  "All the Mods 10": {
    dirs: ["config", "defaultconfigs", "kubejs", "scripts"],
    mods: [
      lmod("create-1.21.1-6.0.6.jar", "Create", { version: "6.0.6", projectId: "create", versionId: "create-606", size: 15122110 }),
      lmod("jei-1.21.1-neoforge-19.21.0.247.jar", "Just Enough Items (JEI)", { version: "19.21.0.247", projectId: "jei", versionId: "jei-1921", size: 1323410, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("journeymap-1.21.1-6.0.0-neoforge.jar", "JourneyMap", { version: "6.0.0", projectId: "journeymap", versionId: "jm-600", size: 5410220, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("ferritecore-7.0.2-neoforge.jar", "FerriteCore", { version: "7.0.2", projectId: "ferrite-core", versionId: "fc-702n", size: 187320, serverSide: "optional", reason: "Server-compatible — Modrinth marks the server side as optional; kept for server-side features or libraries." }),
      lmod("jei-1.21.1-neoforge-19.20.0.245.jar", "Just Enough Items (JEI)", { version: "19.20.0.245", projectId: "jei", versionId: "jei-1920", size: 1300110, decision: "duplicate", remove: true, reason: "Duplicate of “Just Enough Items (JEI)” (jei-1.21.1-neoforge-19.21.0.247.jar) — only the newest copy of this mod is included." }),
      lmod("sodium-0.6.5-neoforge.jar", "Sodium", { version: "0.6.5", size: 2112000, decision: "client-only", remove: true, verified: false, matchedBy: "filename", clientSide: null, serverSide: null, reason: "Known client-only mod (matched “sodium” in its filename). Not found on Modrinth for verification." }),
      lmod("EntityCulling-NeoForge-1.7.1.jar", "EntityCulling", { version: "1.7.1", size: 423300, decision: "client-only", remove: true, verified: false, matchedBy: "filename", clientSide: null, serverSide: null, reason: "Known client-only mod (matched “entityculling” in its filename). Not found on Modrinth for verification." }),
    ],
  },
};

const LAUNCHER_INSTANCES = [
  {
    launcher: "prism", launcherName: "Prism Launcher",
    path: "/home/demo/.local/share/PrismLauncher/instances/Create Above and Beyond",
    gameDir: "/home/demo/.local/share/PrismLauncher/instances/Create Above and Beyond/.minecraft",
    name: "Create: Above & Beyond", mcVersion: "1.20.1", loader: "forge", loaderVersion: "47.2.0",
    modCount: LAUNCHER_TEMPLATES["Create: Above & Beyond"].mods.length, supported: true, issue: null, packName: null, packVersion: "1.20.1",
  },
  {
    launcher: "prism", launcherName: "Prism Launcher",
    path: "/home/demo/.local/share/PrismLauncher/instances/Fabulously Optimized",
    gameDir: "/home/demo/.local/share/PrismLauncher/instances/Fabulously Optimized/.minecraft",
    name: "Fabulously Optimized", mcVersion: "1.21.4", loader: "fabric", loaderVersion: "0.16.10",
    modCount: LAUNCHER_TEMPLATES["Fabulously Optimized"].mods.length, supported: true, issue: null, packName: "Fabulously Optimized", packVersion: "9.10.0",
  },
  {
    launcher: "atlauncher", launcherName: "ATLauncher",
    path: "/home/demo/ATLauncher/Instances/All the Mods 10",
    gameDir: "/home/demo/ATLauncher/Instances/All the Mods 10",
    name: "All the Mods 10", mcVersion: "1.21.1", loader: "neoforge", loaderVersion: "21.1.200",
    modCount: LAUNCHER_TEMPLATES["All the Mods 10"].mods.length, supported: true, issue: null, packName: "All the Mods 10", packVersion: "2.1.0",
  },
  {
    launcher: "prism", launcherName: "Prism Launcher",
    path: "/home/demo/.local/share/PrismLauncher/instances/Old LiteLoader Pack",
    gameDir: "/home/demo/.local/share/PrismLauncher/instances/Old LiteLoader Pack/.minecraft",
    name: "Old LiteLoader Pack", mcVersion: "1.12.2", loader: "", loaderVersion: null,
    modCount: 6, supported: false, issue: "LiteLoader instances are not supported. Fable can only import Fabric, Quilt, Forge, NeoForge or vanilla instances.", packName: null, packVersion: null,
  },
];

function findLauncherInstance(path) {
  return LAUNCHER_INSTANCES.find((i) => i.path === path) || null;
}

function buildMockLauncherAnalysis(inst) {
  const tpl = LAUNCHER_TEMPLATES[inst.name] || { dirs: [], mods: [] };
  const mods = tpl.mods.map((m) => ({ ...m }));
  const count = (d) => mods.filter((m) => m.decision === d).length;
  const removeCount = mods.filter((m) => m.remove).length;
  return {
    instance: { ...inst },
    mods,
    keepCount: mods.length - removeCount,
    removeCount,
    clientOnlyCount: count("client-only"),
    duplicateCount: count("duplicate"),
    wrongLoaderCount: count("wrong-loader"),
    unverifiedCount: count("unverified"),
    dirsToCopy: [...tpl.dirs],
    warnings: [],
  };
}


// ---------------- Existing server folder import (demo data) ----------------

const EXISTING_SERVERS = {
  "/home/demo/servers/paper-survival": {
    path: "/home/demo/servers/paper-survival", name: "Paper Survival", loader: "paper", loaderVersion: "257", mcVersion: "1.21.4",
    port: 25570, motd: "Existing Paper Server", maxPlayers: 30, levelName: "world", eulaAccepted: true,
    jarFile: "paper-1.21.4-257.jar", launchKind: "jar", startupScripts: [], modsCount: 0, pluginsCount: 4,
    worlds: ["world", "world_nether", "world_the_end"], totalSizeBytes: 1482113024, supported: true, issue: null,
    evidence: ["Paper jar detected (paper-1.21.4-257.jar)", "Software identified from logs/latest.log (Paper)"], warnings: [],
  },
  "/home/demo/servers/fabric-1.21.1": {
    path: "/home/demo/servers/fabric-1.21.1", name: "Fabric 1.21.1", loader: "fabric", loaderVersion: "0.16.9", mcVersion: "1.21.1",
    port: 25572, motd: "Fabric Tech Server", maxPlayers: 20, levelName: "world", eulaAccepted: true,
    jarFile: "fabric-server-launch.jar", launchKind: "jar", startupScripts: [], modsCount: 38, pluginsCount: 0,
    worlds: ["world", "world_nether"], totalSizeBytes: 2147483648, supported: true, issue: null,
    evidence: ["Fabric Loader libraries detected (fabric-loader 0.16.9)", "Launch jar detected (fabric-server-launch.jar)"], warnings: [],
  },
  "/home/demo/servers/forge-1.20.1": {
    path: "/home/demo/servers/forge-1.20.1", name: "Forge 1.20.1 Modded", loader: "forge", loaderVersion: "47.3.0", mcVersion: "1.20.1",
    port: 25573, motd: "Modded Forge World", maxPlayers: 20, levelName: "world", eulaAccepted: false,
    jarFile: "run.sh", launchKind: "run_script", startupScripts: ["run.sh"], modsCount: 64, pluginsCount: 0,
    worlds: ["world"], totalSizeBytes: 5368709120, supported: true, issue: null,
    evidence: ["Forge libraries detected (net.minecraftforge.forge 1.20.1-47.3.0)", "Launch script detected (run.sh)"], warnings: [],
  },
  "/home/demo/servers/atm9-server": {
    path: "/home/demo/servers/atm9-server", name: "ATM9 Server", loader: "neoforge", loaderVersion: "21.1.200", mcVersion: "1.21.1",
    port: 25574, motd: "All the Mods 9", maxPlayers: 12, levelName: "world", eulaAccepted: true,
    jarFile: "run.sh", launchKind: "run_script", startupScripts: ["run.sh", "backup.sh"], modsCount: 112, pluginsCount: 0,
    worlds: ["world", "world_nether", "world_the_end"], totalSizeBytes: 8589934592, supported: true, issue: null,
    evidence: ["NeoForge libraries detected (net.neoforged.neoforge 21.1.200)", "Launch script detected (run.sh)"], warnings: [],
  },
  "/home/demo/servers/not-a-server": {
    path: "/home/demo/servers/not-a-server", name: "not-a-server", loader: "", loaderVersion: null, mcVersion: "unknown",
    port: 25565, motd: null, maxPlayers: null, levelName: null, eulaAccepted: false,
    jarFile: "", launchKind: "jar", startupScripts: [], modsCount: 0, pluginsCount: 0,
    worlds: [], totalSizeBytes: 1024, supported: false,
    issue: "No launchable server jar or Forge/NeoForge run script was found in this folder.",
    evidence: ["No loader metadata found"], warnings: [],
  },
  "/home/demo/servers/custom-script-forge": {
    path: "/home/demo/servers/custom-script-forge", name: "Custom Script Forge", loader: "forge", loaderVersion: "47.2.0", mcVersion: "1.20.1",
    port: 25576, motd: "Started by launch.sh", maxPlayers: 20, levelName: "world", eulaAccepted: true,
    jarFile: "", launchKind: "jar", startupScripts: ["launch.sh", "start-server.sh"], modsCount: 12, pluginsCount: 0,
    worlds: ["world"], totalSizeBytes: 3221225472, supported: false,
    issue: "Forge libraries were found, but no run.sh/start.sh launch script or launch jar exists. Select a startup script manually.",
    evidence: ["Forge libraries detected (net.minecraftforge.forge 1.20.1-47.2.0)"], warnings: [],
  },
};

function resolveMockExisting(path) {
  const p = String(path || "");
  if (EXISTING_SERVERS[p]) return EXISTING_SERVERS[p];
  if (/custom|custom-script/i.test(p)) return EXISTING_SERVERS["/home/demo/servers/custom-script-forge"];
  if (p === "mock://existing-server" || /paper|survival/i.test(p)) return EXISTING_SERVERS["/home/demo/servers/paper-survival"];
  if (/neoforge|atm/i.test(p)) return EXISTING_SERVERS["/home/demo/servers/atm9-server"];
  if (/forge/i.test(p)) return EXISTING_SERVERS["/home/demo/servers/forge-1.20.1"];
  if (/fabric/i.test(p)) return EXISTING_SERVERS["/home/demo/servers/fabric-1.21.1"];
  if (/empty|bad|not-a-server/i.test(p)) return EXISTING_SERVERS["/home/demo/servers/not-a-server"];
  return null;
}

// ---------------- Command dispatcher ----------------

export async function mockInvoke(cmd, args = {}) {
  switch (cmd) {
    case "get_meta":
      return { ...meta, defaultPort: suggestPort() };
    case "suggest_port":
      return suggestPort();
    case "probe_java_cmd": {
      const found = JAVA.find((j) => j.path === args.path) || (args.path && /java/i.test(args.path) ? { path: args.path, version: "21.0.5", major: 21, vendor: "OpenJDK", arch: "x86_64" } : null);
      if (!found) fail(`Could not run Java at ${args.path}`);
      return found;
    }
    case "get_game_versions":
      return mockGameVersions(args.loader);
    case "get_loader_builds":
      return mockBuilds(args.loader, args.mcVersion);
    case "list_servers":
      return SERVERS.map((s) => ({ ...s }));
    case "get_runtimes":
      return SERVERS.map((s) => runtimeView(s.id));
    case "get_runtime":
      return runtimeView(args.id);
    case "get_server_stats": {
      const rt = runtimeView(args.id);
      const active = rt.status === "running" || rt.status === "starting";
      const cfg = SERVERS.find((s) => s.id === args.id) || { memoryMaxMb: 2048 };
      const h = (statsHistory[args.id] ||= { cpu: 18, mem: 0.42 });
      h.cpu = Math.max(4, Math.min(88, h.cpu + (Math.random() - 0.5) * 14));
      h.mem = Math.max(0.28, Math.min(0.86, h.mem + (Math.random() - 0.5) * 0.05));
      const memMb = active ? (rt.status === "starting" ? h.mem * 0.5 : h.mem) * cfg.memoryMaxMb : 0;
      return {
        cpuPercent: active ? (rt.status === "starting" ? h.cpu * 0.8 : h.cpu) : 0,
        memoryBytes: Math.round(memMb * 1024 * 1024),
        memoryMb: Math.round(memMb),
        uptimeSecs: rt.uptimeSecs,
        players: rt.players,
        status: rt.status,
        pid: rt.pid,
        startedAt: rt.startedAt,
        exitCode: rt.exitCode,
      };
    }
    case "start_server": {
      const p = mockStart(args.id).catch((e) => {
        emit("server-error", { serverId: args.id, message: e.message });
        throw e;
      });
      return p;
    }
    case "stop_server": {
      const rt = runtimes[args.id];
      if (!rt || !["running", "starting"].includes(rt.status)) fail("Server is not running");
      if (rt.status === "stopping") fail("Server is already stopping");
      const wasStarting = rt.status === "starting";
      setStatus(args.id, "stopping");
      emitStatus(args.id, "stopping");
      (async () => {
        await sleep(wasStarting ? 1300 : 750);
        pushLog(args.id, "[Server thread/INFO]: Stopping the server");
        await sleep(250);
        setStatus(args.id, "stopped");
        emitStatus(args.id, "stopped", 0);
        finalizeCloudStop(args.id);
      })();
      return null;
    }
    case "kill_server": {
      const rt = runtimes[args.id];
      if (!rt || !rt.pid) fail("Server is not running");
      setStatus(args.id, "stopping");
      emitStatus(args.id, "stopping");
      setTimeout(() => {
        pushLog(args.id, "Server stopped.", "system");
        setStatus(args.id, "stopped");
        emitStatus(args.id, "stopped", 137);
      }, 250);
      return null;
    }
    case "restart_server": {
      const rt = runtimes[args.id];
      (async () => {
        if (rt && ["running", "starting"].includes(rt.status)) {
          setStatus(args.id, "stopping");
          emitStatus(args.id, "stopping");
          await sleep(700);
          pushLog(args.id, "[Server thread/INFO]: Stopping the server");
          await sleep(250);
          setStatus(args.id, "stopped");
          emitStatus(args.id, "stopped", 0);
          await sleep(350);
        }
        try {
          await mockStart(args.id);
        } catch (e) {
          emit("server-error", { serverId: args.id, message: e.message });
        }
      })();
      return null;
    }
    case "send_command": {
      const rt = runtimes[args.id];
      if (!rt || !["running", "starting"].includes(rt.status)) fail("Server is not running");
      const command = String(args.command || "").trim();
      if (!command) fail("Command is empty");
      pushLog(args.id, `> ${command}`, "command");
      const root = command.split(/\s+/)[0].toLowerCase();
      setTimeout(() => {
        try {
          const live = runtimes[args.id];
          if (!live) return;
          if (root === "stop") {
            if (live.status === "running") {
              setStatus(args.id, "stopping");
              emitStatus(args.id, "stopping");
              (async () => {
                await sleep(600);
                pushLog(args.id, "[Server thread/INFO]: Stopping the server");
                await sleep(250);
                setStatus(args.id, "stopped");
                emitStatus(args.id, "stopped", 0);
              })();
            }
            return;
          }
          if (live.status !== "running") return;
          const text = command.slice(root.length).trim();
          const parts = text.split(/\s+/).filter(Boolean);
          const info = (msg) => pushLog(args.id, `[Server thread/INFO]: ${msg}`);
          const readJson = (rel, fallback) => {
            try { return JSON.parse(vfs[args.id]?.files[rel] ?? "null") ?? fallback; } catch { return fallback; }
          };
          const writeJson = (rel, data) => vfsWrite(args.id, rel, JSON.stringify(data, null, 2));
          const setProp = (key, value) => {
            const lines = asText(args.id, "server.properties").split("\n");
            let found = false;
            const out = lines.map((l) => (l.startsWith(key + "=") ? ((found = true), `${key}=${value}`) : l));
            if (!found) out.push(`${key}=${value}`);
            vfsWrite(args.id, "server.properties", out.join("\n"));
          };
          const target = parts[0] || "";
          const state = () => runtimes[args.id];
          if (root === "list") {
            const names = state().players || [];
            info(names.length ? `There are ${names.length} of a max of 20 players online: ${names.join(", ")}` : "There are 0 of a max of 20 players online:");
          } else if (root === "save-all") {
            info("Saved the game");
          } else if (root === "say") {
            info(`[Server] ${text}`);
          } else if (root === "tps") {
            info("TPS from last 1m, 5m, 15m: 20.0, 20.0, 20.0");
          } else if (root === "whitelist") {
            const sub = (parts[0] || "list").toLowerCase();
            const name = parts[1] || "";
            if (sub === "on" || sub === "off") {
              setProp("white-list", sub === "on" ? "true" : "false");
              info(`Whitelist is ${sub === "on" ? "turned on" : "turned off"}`);
            } else if (sub === "add" && name) {
              const list = readJson("whitelist.json", []);
              if (list.some((p) => String(p.name).toLowerCase() === name.toLowerCase())) {
                info(`${name} is already whitelisted`);
              } else {
                list.push({ uuid: uid(), name });
                writeJson("whitelist.json", list);
                info(`Added ${name} to the whitelist`);
              }
            } else if (sub === "remove" && name) {
              const list = readJson("whitelist.json", []).filter((p) => String(p.name).toLowerCase() !== name.toLowerCase());
              writeJson("whitelist.json", list);
              info(`Removed ${name} from the whitelist`);
            } else if (sub === "list") {
              const names = readJson("whitelist.json", []).map((p) => p.name);
              info(names.length ? `There are ${names.length} whitelisted players: ${names.join(", ")}` : "There are no whitelisted players");
            } else {
              info("Unknown or incomplete command, see below for error");
            }
          } else if (root === "op" || root === "deop") {
            const name = parts[0] || "";
            let list = readJson("ops.json", []);
            if (root === "op") {
              if (!list.some((o) => String(o.name).toLowerCase() === name.toLowerCase())) {
                list.push({ uuid: uid(), name, level: 4, bypassesPlayerLimit: false, by: "Server", created: nowIso() });
              }
              info(`Made ${name} a server operator`);
            } else {
              list = list.filter((o) => String(o.name).toLowerCase() !== name.toLowerCase());
              info(`Made ${name} no longer a server operator`);
            }
            writeJson("ops.json", list);
          } else if (root === "kick") {
            state().players = (state().players || []).filter((p) => p.toLowerCase() !== target.toLowerCase());
            info(`Kicked ${target}: Kicked by an operator`);
          } else if (root === "ban") {
            const name = parts[0] || "";
            state().players = (state().players || []).filter((p) => p.toLowerCase() !== name.toLowerCase());
            const list = readJson("banned-players.json", []);
            if (!list.some((b) => String(b.name).toLowerCase() === name.toLowerCase())) {
              list.push({ uuid: uid(), name, created: nowIso(), source: "Server", expires: "forever", reason: "Banned by an operator." });
            }
            writeJson("banned-players.json", list);
            info(`Banned ${name}: Banned by an operator`);
          } else if (root === "pardon") {
            const list = readJson("banned-players.json", []).filter((b) => String(b.name).toLowerCase() !== target.toLowerCase());
            writeJson("banned-players.json", list);
            info(`pardon ${target}`);
          } else if (root === "pardon-ip") {
            const list = readJson("banned-ips.json", []).filter((b) => String(b.ip) !== target);
            writeJson("banned-ips.json", list);
            info(`pardon-ip ${target}`);
          } else {
            info("Unknown or incomplete command, see below for error");
          }
        } catch (e) {
          pushLog(args.id, `[Server thread/WARN]: Command failed: ${e.message}`);
        }
      }, 160);
      return null;
    }
    case "get_logs":
      return (logs[args.id] || []).slice(-2000);
    case "get_disk_usage": {
      const fs = vfs[args.id] || { files: {} };
      const map = {};
      let total = 0;
      for (const [f, v] of Object.entries(fs.files)) {
        const size = typeof v === "string" ? new Blob([v]).size : v.size || 0;
        const top = f.includes("/") ? f.split("/")[0] : f.endsWith(".jar") ? "Server jars" : "Root files";
        map[top] = (map[top] || 0) + size;
        total += size;
      }
      const breakdown = Object.entries(map).map(([name, bytes]) => ({ name, bytes })).filter((d) => d.bytes > 0).sort((a, b) => b.bytes - a.bytes);
      return { totalBytes: total, breakdown };
    }
    case "open_server_path":
    case "open_data_dir":
    case "open_external_url":
    case "copy_file_out":
    case "copy_backup_out":
      return null;
    case "create_server": {
      const req = args.req;
      if (!req?.eulaAccepted) fail("You must accept the Minecraft EULA to create a server");
      if (SERVERS.some((s) => s.port === Number(req.port))) fail(`Port ${req.port} is already assigned to another server`);
      const id = req.id;
      let launcherPlan = null;
      const steps = [
        [7, "prepare", "Preparing server directory…"],
        [22, "software", `Resolving ${req.loader}…`],
        [42, "download", `Downloading ${req.loader} server files…`],
        [66, "installer", req.loader === "forge" || req.loader === "neoforge" ? "Running installer (downloading libraries)…" : `Installing ${req.loader}…`],
        [84, "finalize", "Writing server.properties and eula.txt…"],
      ];
      let loader = req.loader;
      let mc = req.mcVersion;
      let loaderVersion = req.loaderVersion || null;
      let modpack = null;
      if (req.localModpackPath) {
        const info = mockFramePack(req.localModpackPath, req);
        loader = info.loader || loader;
        mc = info.mcVersion || mc;
        loaderVersion = info.loaderVersion || loaderVersion;
        modpack = { projectId: null, versionId: "local", title: info.name, versionNumber: info.versionId, iconUrl: null };
        steps[1] = [22, "modpack", "Reading modpack manifest…"];
        steps[2] = [42, "modpack", `Downloading ${info.serverFileCount} server-side modpack files…`];
        steps[3] = [66, "modpack", "Applying modpack overrides…"];
      } else if (req.modpackVersionId) {
        loader = loader || "fabric";
        modpack = { projectId: req.modpackProjectId || null, versionId: req.modpackVersionId, title: req.modpackTitle || "Modpack", versionNumber: req.modpackVersionNumber || null, iconUrl: req.modpackIconUrl || null };
      } else if (req.launcherInstancePath) {
        const inst = findLauncherInstance(req.launcherInstancePath);
        if (!inst) fail("That launcher instance is no longer available. Go back and scan again.");
        if (!inst.supported) fail(inst.issue || "This launcher instance cannot be imported");
        const analysis = buildMockLauncherAnalysis(inst);
        const selected = req.launcherSelectedMods ? new Set(req.launcherSelectedMods) : null;
        const includedMods = analysis.mods.filter((m) => (selected ? selected.has(m.fileName) : !m.remove));
        loader = inst.loader;
        mc = inst.mcVersion;
        loaderVersion = inst.loaderVersion;
        modpack = { projectId: null, versionId: `launcher:${inst.launcher}`, title: inst.name, versionNumber: inst.launcherName, iconUrl: null };
        launcherPlan = { inst, analysis, includedMods };
        steps.splice(0, steps.length,
          [4, "launcher", `Reading ${inst.launcherName} instance…`],
          [18, "launcher", `Analyzing ${analysis.mods.length} mods and removing incompatible jars…`],
          [34, "software", `Installing ${loader}…`],
          [50, "download", `Downloading ${loader} server files…`],
          [68, "installer", loader === "forge" || loader === "neoforge" ? "Running installer (downloading libraries)…" : `Installing ${loader}…`],
          [84, "launcher", `Copying ${includedMods.length} server mods and configs…`],
        );
      }
      for (const [percent, stage, message] of steps) {
        emit("install-progress", { serverId: id, percent, stage, message, indeterminate: stage === "installer" || stage === "modpack" });
        await sleep(360);
      }
      const cfg = {
        id,
        name: req.name.trim(),
        loader,
        loaderVersion: loader === "vanilla" ? mc : loaderVersion,
        mcVersion: mc,
        javaPath: req.javaPath || "java",
        javaMajor: req.javaMajor || 21,
        memoryMinMb: req.memoryMinMb || req.memoryMaxMb,
        memoryMaxMb: req.memoryMaxMb,
        port: Number(req.port),
        eulaAccepted: true,
        jvmArgs: req.jvmArgs || "",
        jarFile: "server.jar",
        launchKind: "jar",
        modpack,
        createdAt: nowIso(),
        lastStartedAt: null,
        autoStart: false,
        autoRestart: false,
        autoRestartDelaySecs: 10,
        notes: "",
      };
      if (launcherPlan) {
        const a = launcherPlan.analysis;
        const parts = [];
        if (a.clientOnlyCount) parts.push(`${a.clientOnlyCount} client-only`);
        if (a.duplicateCount) parts.push(`${a.duplicateCount} duplicate`);
        if (a.wrongLoaderCount) parts.push(`${a.wrongLoaderCount} loader-incompatible`);
        cfg.notes = `Imported from ${a.instance.launcherName} instance "${a.instance.name}" (${loader} ${mc}). ${launcherPlan.includedMods.length} server mods kept` + (parts.length ? `; automatically removed ${parts.join(", ")}` : "") + ".";
      }
      SERVERS.unshift(cfg);
      runtimes[id] = { status: "stopped", pid: null, startedAt: null, players: [], exitCode: null };
      logs[id] = [];
      content[id] = [];
      backups[id] = [];
      tasks[id] = [];
      const seedFiles = {
        "eula.txt": "eula=true\n",
        "server.properties": basicProperties(cfg),
        "server.jar": { size: 48_000_000 },
        "logs/latest.log": "",
        "whitelist.json": "[]\n",
        "ops.json": "[]\n",
        "banned-players.json": "[]\n",
        "banned-ips.json": "[]\n",
        "world/level.dat": { size: 150000 },
        "README.txt": `${cfg.name}\n${loader} ${mc}\nCreated with Fable Servers.\n`,
      };
      if (req.jvmArgs) seedFiles["user_jvm_args.txt"] = `-Xms${cfg.memoryMinMb}M\n-Xmx${cfg.memoryMaxMb}M\n${req.jvmArgs}\n`;
      if (loader === "fabric" || loader === "quilt" || loader === "forge" || loader === "neoforge") {
        if (modpack && !launcherPlan) {
          seedFiles["mods/example-mod-1.0.0.jar"] = { size: 1410220 };
          seedFiles["config/modpack-common.toml"] = "# Generated from the modpack\nenabled = true\n";
          content[id].push({ filename: "example-mod-1.0.0.jar", relPath: "mods/example-mod-1.0.0.jar", title: "Example Mod (from pack)", projectId: null, versionId: null, versionNumber: "1.0.0", projectType: "mod", category: "mod", enabled: true, size: 1410220, iconUrl: null, tracked: false, installedAt: null });
        }
      }
      if (loader === "paper" || loader === "purpur" || loader === "folia") {
        seedFiles["plugins/.keep"] = "";
      }
      const extraDirs = [];
      if (launcherPlan) {
        const a = launcherPlan.analysis;
        for (const m of launcherPlan.includedMods) {
          const rel = `mods/${m.fileName}`;
          seedFiles[rel] = { size: m.size || 900000 };
          if (m.projectId && m.versionId) {
            content[id].push({ filename: m.fileName, relPath: rel, title: m.title, projectId: m.projectId, versionId: m.versionId, versionNumber: m.version || "unknown", projectType: "mod", category: "mod", enabled: true, size: m.size || 900000, iconUrl: m.iconUrl || null, tracked: true, installedAt: nowIso() });
          } else {
            content[id].push({ filename: m.fileName, relPath: rel, title: m.title, projectId: null, versionId: null, versionNumber: null, projectType: "mod", category: "mod", enabled: true, size: m.size || 900000, iconUrl: null, tracked: false, installedAt: null });
          }
        }
        for (const d of ["config", "defaultconfigs", "kubejs", "scripts"]) {
          if (a.dirsToCopy.includes(d)) {
            extraDirs.push(d);
            seedFiles[`${d}/from-instance.txt`] = `# Copied from ${a.instance.launcherName} instance "${a.instance.name}"\n`;
          }
        }
        if (extraDirs.includes("config")) seedFiles["config/instance-common.toml"] = "# Example config copied from the launcher instance\nenabled = true\n";
        if (extraDirs.includes("kubejs")) seedFiles["kubejs/server_scripts/example.js"] = "// KubeJS server script copied from the launcher instance\n";
      }
      seedVfs(id, seedFiles, ["logs", "world", "mods", "plugins", "config", ...extraDirs]);
      emit("install-progress", { serverId: id, percent: 100, stage: "done", message: "Server created successfully", indeterminate: false });
      return { ...cfg };
    }
    case "update_server": {
      const req = args.req;
      const cfg = SERVERS.find((s) => s.id === req.id);
      if (!cfg) fail("Server not found");
      if (SERVERS.some((s) => s.id !== req.id && s.port === Number(req.port))) fail(`Port ${req.port} is already assigned to another server`);
      Object.assign(cfg, {
        name: req.name.trim(),
        javaPath: req.javaPath,
        javaMajor: req.javaMajor ?? cfg.javaMajor,
        memoryMinMb: req.memoryMinMb || req.memoryMaxMb,
        memoryMaxMb: req.memoryMaxMb,
        port: Number(req.port),
        jvmArgs: req.jvmArgs || "",
        autoStart: !!req.autoStart,
        autoRestart: !!req.autoRestart,
        autoRestartDelaySecs: req.autoRestartDelaySecs,
        notes: req.notes || "",
      });
      return { ...cfg };
    }
    case "delete_server": {
      const idx = SERVERS.findIndex((s) => s.id === args.id);
      if (idx === -1) fail("Server not found");
      SERVERS.splice(idx, 1);
      delete runtimes[args.id];
      delete logs[args.id];
      delete vfs[args.id];
      delete content[args.id];
      delete backups[args.id];
      delete tasks[args.id];
      cloudLinks = cloudLinks.filter((l) => l.serverId !== args.id);
      return null;
    }
    case "read_properties":
      return parseProps(asText(args.id, "server.properties")).map(([key, value]) => ({ key, value }));
    case "write_properties": {
      const lines = ["#Minecraft server properties", "#Managed by Fable Servers"];
      for (const e of args.entries || []) lines.push(`${e.key}=${String(e.value).replace(/[\r\n]/g, " ")}`);
      vfsWrite(args.id, "server.properties", lines.join("\n") + "\n");
      return null;
    }
    case "list_dir":
      return vfsList(args.id, args.relPath || "");
    case "read_text_file": {
      const rel = normPath(args.relPath);
      const fs = vfs[args.id];
      if (!fs?.files[rel] && fs?.files[rel] !== "") fail(`Could not read ${rel}: file not found`);
      const content = asText(args.id, rel);
      const size = new Blob([content]).size;
      return { path: rel, content: size > 2 * 1024 * 1024 ? content.slice(0, 2 * 1024 * 1024) : content, size, truncated: size > 2 * 1024 * 1024 };
    }
    case "write_text_file":
      if (normPath(args.relPath).startsWith(".fable")) fail("That folder is managed by Fable Servers");
      vfsWrite(args.id, args.relPath, args.content);
      return null;
    case "create_dir": {
      const p = normPath(args.relPath);
      if (!p) fail("Folder name is required");
      const fs = vfs[args.id];
      if (fs.dirs.includes(p) || fs.files[p] !== undefined) fail("A file or folder with that name already exists");
      const parts = p.split("/");
      let acc = "";
      for (const part of parts) {
        acc = acc ? `${acc}/${part}` : part;
        if (!fs.dirs.includes(acc)) fs.dirs.push(acc);
      }
      return null;
    }
    case "delete_path": {
      if (!vfsRemove(args.id, args.relPath)) fail("Could not find file");
      return null;
    }
    case "rename_path": {
      const fs = vfs[args.id];
      const from = normPath(args.fromPath);
      const to = normPath(args.toPath);
      if (fs.files[from] !== undefined) {
        fs.files[to] = fs.files[from];
        delete fs.files[from];
        // rename child files if directory-like? files only here
      } else if (fs.dirs.includes(from)) {
        for (const f of Object.keys(fs.files)) if (f.startsWith(from + "/")) { fs.files[to + f.slice(from.length)] = fs.files[f]; delete fs.files[f]; }
        fs.dirs = fs.dirs.map((d) => (d === from || d.startsWith(from + "/") ? to + d.slice(from.length) : d));
      } else fail("The original file no longer exists");
      if (fs.files[to] !== undefined && from === to) fail("A file or folder with the new name already exists");
      return null;
    }
    case "copy_local_file": {
      const name = BASENAME(args.sourcePath);
      const rel = joinPath(args.relDir, name);
      if (vfs[args.id].files[rel] !== undefined) fail(`'${name}' already exists in this folder`);
      vfsWrite(args.id, rel, { size: 800000 + (name.length * 3100) });
      return rel;
    }
    case "modrinth_search": {
      const p = args.params || {};
      const facets = [[`project_type:${p.projectType || "mod"}`]];
      if (p.gameVersion) facets.push([`versions:${p.gameVersion}`]);
      const searchLoaders = (p.loaders && p.loaders.length ? p.loaders : p.loader ? [p.loader] : []);
      if (searchLoaders.length && ["mod", "plugin", "modpack", "shader"].includes(p.projectType)) facets.push(searchLoaders.map((l) => `categories:${l}`));
      if (p.serverOnly) facets.push(["server_side:required", "server_side:optional"]);
      const qs = new URLSearchParams({
        query: p.query || "",
        facets: JSON.stringify(facets),
        index: p.sort || "relevance",
        offset: String(p.offset || 0),
        limit: String(p.limit || 15),
      });
      const data = await mr(`/search?${qs.toString()}`);
      return { hits: (data.hits || []).map(mapHit), offset: data.offset || 0, limit: data.limit || p.limit || 15, totalHits: data.total_hits || 0 };
    }
    case "modrinth_project": {
      const data = await mr(`/project/${encodeURIComponent(args.idOrSlug)}`);
      return mapProject(data);
    }
    case "modrinth_versions": {
      const qs = new URLSearchParams();
      if (args.gameVersion) qs.set("game_versions", JSON.stringify([args.gameVersion]));
      if (args.loader) qs.set("loaders", JSON.stringify([args.loader]));
      const data = await mr(`/project/${encodeURIComponent(args.project)}/version?${qs.toString()}`);
      return (Array.isArray(data) ? data : []).map(mapVersion);
    }
    case "modrinth_install": {
      const req = args.req;
      const cfg = SERVERS.find((s) => s.id === req.serverId);
      if (!cfg) fail("Server not found");
      const proj = await mockInvoke("modrinth_project", { idOrSlug: req.projectId });
      let versions = await mockInvoke("modrinth_versions", { project: req.projectId });
      let ver = req.versionId ? versions.find((v) => v.id === req.versionId) : null;
      if (req.versionId && !ver) ver = await mr(`/version/${req.versionId}`).then(mapVersion).catch(() => null);
      if (!ver) {
        const compat = compatFor(cfg.loader, proj.projectType);
        ver = versions.find((v) => v.gameVersions.includes(cfg.mcVersion) && (!compat.length || v.loaders.some((l) => compat.includes(l)))) || versions[0];
      }
      if (!ver) fail("No versions available for this project");
      const file = ver.files.find((f) => f.primary) || ver.files[0] || { filename: `${proj.slug}-${ver.versionNumber}.jar`, size: 1200000 };
      const item = makeItem(cfg, proj, ver, file);
      // remove old files for this project
      const existing = content[cfg.id] || [];
      for (const old of existing.filter((x) => x.projectId === proj.id)) {
        if (old.relPath !== item.relPath) vfsRemove(cfg.id, old.relPath);
      }
      if (req.replacePath && req.replacePath !== item.relPath) vfsRemove(cfg.id, req.replacePath);
      content[cfg.id] = [...existing.filter((x) => x.projectId !== proj.id && x.relPath !== req.replacePath), item];
      vfsWrite(cfg.id, item.relPath, { size: item.size });
      emit("content-changed", { serverId: cfg.id });
      return [item];
    }
    case "list_content":
      return (content[args.id] || []).map((x) => {
        const fs = vfs[args.id];
        const exists = fs && fs.files[x.relPath] !== undefined;
        const disabled = fs && fs.files[x.relPath + ".disabled"] !== undefined;
        if (fs && !exists && !disabled) return null;
        return { ...x, enabled: disabled ? false : true };
      }).filter(Boolean);
    case "toggle_content": {
      const fs = vfs[args.id];
      const rel = args.relPath;
      const item = (content[args.id] || []).find((x) => x.relPath === rel);
      if (!fs || !item) fail("That file no longer exists");
      if (fs.files[rel] !== undefined) {
        fs.files[rel + ".disabled"] = fs.files[rel];
        delete fs.files[rel];
        item.enabled = false;
      } else if (fs.files[rel + ".disabled"] !== undefined) {
        fs.files[rel] = fs.files[rel + ".disabled"];
        delete fs.files[rel + ".disabled"];
        item.enabled = true;
      } else fail("That file no longer exists");
      emit("content-changed", { serverId: args.id });
      return item.enabled;
    }
    case "remove_content": {
      const fs = vfs[args.id];
      const rel = args.relPath;
      if (fs) {
        delete fs.files[rel];
        delete fs.files[rel + ".disabled"];
      }
      content[args.id] = (content[args.id] || []).filter((x) => x.relPath !== rel);
      emit("content-changed", { serverId: args.id });
      return null;
    }
    case "import_local_content": {
      const cfg = SERVERS.find((s) => s.id === args.id);
      if (!cfg) fail("Server not found");
      const dir = categoryDirFor(cfg, args.projectType);
      const added = [];
      for (const src of args.sourcePaths || []) {
        const filename = BASENAME(src);
        const relPath = `${dir}/${filename}`;
        vfsWrite(args.id, relPath, { size: 950000 + filename.length * 2100 });
        const item = { filename, relPath, title: filename.replace(/\.(jar|zip)$/i, "").replace(/[-_]/g, " "), projectId: null, versionId: null, versionNumber: null, projectType: args.projectType, category: args.projectType, enabled: true, size: 950000 + filename.length * 2100, iconUrl: null, tracked: false, installedAt: null };
        const list = (content[args.id] || []).filter((x) => x.relPath !== relPath);
        list.push(item);
        content[args.id] = list;
        added.push(item);
      }
      emit("content-changed", { serverId: args.id });
      return added;
    }
    case "check_updates":
      return [];
    case "scan_launcher_instances":
      return {
        instances: LAUNCHER_INSTANCES.map((i) => ({ ...i })),
        searchedPaths: ["/home/demo/.local/share/PrismLauncher/instances", "/home/demo/ATLauncher/Instances"],
      };
    case "scan_launcher_folder": {
      if (/empty/i.test(String(args.path || ""))) fail("No Prism Launcher or ATLauncher instances were found in that folder");
      return LAUNCHER_INSTANCES.map((i) => ({ ...i }));
    }
    case "analyze_launcher_instance": {
      const inst = findLauncherInstance(args.path);
      if (!inst) fail("This folder is not a Prism Launcher or ATLauncher instance");
      if (!inst.supported) fail(inst.issue || "This launcher instance cannot be imported");
      const analysis = buildMockLauncherAnalysis(inst);
      const stages = [
        [3, "metadata", "Reading launcher instance metadata…"],
        [8, "hashing", "Reading mod jars and computing SHA-512 hashes…"],
        [16, "lookup", `Identifying ${analysis.mods.length} mods on Modrinth…`],
        [38, "projects", `Checking server compatibility for ${new Set(analysis.mods.map((m) => m.projectId).filter(Boolean)).size} mod projects…`],
        [78, "projects", "Checking server compatibility…"],
        [94, "classify", "Classifying mods and removing client-only, duplicate and wrong-loader jars…"],
        [100, "done", "Analysis complete"],
      ];
      for (const [percent, stage, message] of stages) {
        emit("launcher-scan-progress", { path: inst.path, stage, message, percent });
        await sleep(170);
      }
      return analysis;
    }
    case "inspect_existing_server": {
      const base = resolveMockExisting(args.path);
      if (!base) fail(`Server folder not found: ${args.path}`);
      const info = { ...base, evidence: [...base.evidence], warnings: [...base.warnings], worlds: [...base.worlds], startupScripts: [...(base.startupScripts || [])] };
      const script = args.startupScript ? String(args.startupScript).trim() : "";
      if (script) {
        if (script.includes("..")) fail("The startup script must be inside the server folder.");
        const fileName = script.replace(/\\/g, "/").split("/").filter(Boolean).pop() || "";
        if (!/\.(sh|bat|cmd|command)$/i.test(fileName)) fail("Choose a startup script ending in .sh, .bat, .cmd or .command.");
        info.jarFile = fileName;
        info.launchKind = "run_script";
        info.supported = true;
        info.issue = null;
        if (!info.loader) info.loader = "vanilla";
        info.evidence.push(`Custom startup script selected (${fileName})`);
        if (!info.startupScripts.includes(fileName)) info.startupScripts.unshift(fileName);
      }
      return info;
    }
    case "import_existing_server": {
      const req = args.req || {};
      const baseInfo = resolveMockExisting(req.sourcePath);
      if (!baseInfo) fail(`Server folder not found: ${req.sourcePath}`);
      const info = (await mockInvoke("inspect_existing_server", { path: req.sourcePath, startupScript: req.startupScript || null }));
      if (!info.supported) fail(info.issue || "This folder cannot be imported as a server");
      if (!req.eulaAccepted) fail("You must accept the Minecraft EULA to import a server");
      if (!req.name || !req.name.trim()) fail("Server name is required");
      if (SERVERS.some((s) => s.port === Number(req.port))) fail(`Port ${req.port} is already assigned to another server`);
      if (req.mode !== "move" && req.mode !== "copy") fail("Import mode must be move or copy");
      if (!["paper", "purpur", "folia", "fabric", "quilt", "forge", "neoforge", "velocity", "waterfall", "bungeecord", "vanilla"].includes(info.loader)) fail("Unsupported loader");
      const id = req.id;
      const steps = req.mode === "move"
        ? [[4, "import", "Checking existing server folder…"], [12, "import", "Moving server folder into Fable's data directory…"], [78, "import", "Server folder moved"], [86, "finalize", "Updating server.properties port and eula.txt…"]]
        : [[4, "import", "Checking existing server folder…"], [12, "import", "Copying server files (the original folder stays untouched)…"], [44, "import", "Copying server files (128/256)…"], [78, "import", "Files copied"], [86, "finalize", "Updating server.properties port and eula.txt…"]];
      for (const [percent, stage, message] of steps) {
        emit("install-progress", { serverId: id, percent, stage, message, indeterminate: false });
        await sleep(340);
      }
      const cfg = {
        id, name: req.name.trim(), loader: info.loader, loaderVersion: info.loaderVersion, mcVersion: info.mcVersion,
        javaPath: req.javaPath || "java", javaMajor: req.javaMajor || 21,
        memoryMinMb: req.memoryMinMb || req.memoryMaxMb, memoryMaxMb: req.memoryMaxMb, port: Number(req.port),
        eulaAccepted: true, jvmArgs: req.jvmArgs || "", jarFile: info.jarFile, launchKind: info.launchKind,
        modpack: null, createdAt: nowIso(), lastStartedAt: null, autoStart: false, autoRestart: false, autoRestartDelaySecs: 10,
        notes: `Imported existing server folder (${req.mode}). Original location: ${info.path}. ${info.evidence.join("; ")}${info.warnings.length ? " Notes: " + info.warnings.join(" ") : ""}`,
      };
      SERVERS.unshift(cfg);
      runtimes[id] = { status: "stopped", pid: null, startedAt: null, players: [], exitCode: null };
      logs[id] = [];
      content[id] = [];
      backups[id] = [];
      tasks[id] = [];
      const worldName = info.levelName || "world";
      const seedFiles = {
        "eula.txt": "eula=true\n",
        "server.properties": `#Minecraft server properties\n#Preserved from the existing server folder\nserver-port=${cfg.port}\nmotd=${info.motd || cfg.name}\nmax-players=${info.maxPlayers || 20}\nlevel-name=${worldName}\ndifficulty=normal\ngamemode=survival\nonline-mode=true\nwhite-list=false\n`,
        "logs/latest.log": `[12:00:00] [Server thread/INFO]: Starting minecraft server version ${info.mcVersion}\n`,
        "whitelist.json": "[]\n", "ops.json": "[]\n", "banned-players.json": "[]\n", "banned-ips.json": "[]\n",
        "README.txt": `${cfg.name}\nImported existing ${info.loader} ${info.mcVersion} server folder.\n`,
      };
      const dirs = ["logs", "mods", "plugins", "config"];
      for (const w of info.worlds || [worldName]) {
        seedFiles[`${w}/level.dat`] = { size: 184320 };
        if (!dirs.includes(w)) dirs.push(w);
      }
      if (info.launchKind === "run_script") {
        seedFiles[info.jarFile || "run.sh"] = "#!/usr/bin/env sh\njava @user_jvm_args.txt @libraries/.../unix_args.txt \"$@\"\n";
        seedFiles["user_jvm_args.txt"] = `-Xms${cfg.memoryMinMb}M\n-Xmx${cfg.memoryMaxMb}M\n`;
        seedFiles[`libraries/${info.loader === "neoforge" ? "net/neoforged/neoforge/21.1.200" : "net/minecraftforge/forge/1.20.1-47.3.0"}/unix_args.txt`] = "# placeholder for demo\n";
      } else {
        seedFiles[info.jarFile || "server.jar"] = { size: 51437498 };
      }
      let modSamples = [];
      let pluginSamples = [];
      if (info.loader === "paper" || info.loader === "purpur" || info.loader === "folia") {
        pluginSamples = ["EssentialsX.jar", "LuckPerms.jar", "WorldEdit.jar", "Vault.jar"];
        for (const f of pluginSamples) {
          seedFiles[`plugins/${f}`] = { size: 1843200 };
          content[id].push({ filename: f, relPath: `plugins/${f}`, title: f.replace(".jar", ""), projectId: null, versionId: null, versionNumber: null, projectType: "plugin", category: "plugin", enabled: true, size: 1843200, iconUrl: null, tracked: false, installedAt: null });
        }
        seedFiles["config/paper-global.yml"] = "misc:\n  max-joins-per-tick: 5\n";
      } else if (info.loader === "fabric" || info.loader === "quilt") {
        modSamples = ["fabric-api.jar", "lithium.jar", "ferritecore.jar"];
        for (const f of modSamples) {
          seedFiles[`mods/${f}`] = { size: 1843200 };
          content[id].push({ filename: f, relPath: `mods/${f}`, title: f.replace(".jar", ""), projectId: null, versionId: null, versionNumber: null, projectType: "mod", category: "mod", enabled: true, size: 1843200, iconUrl: null, tracked: false, installedAt: null });
        }
        seedFiles["config/fabric_loader_dependencies.json"] = "{}\n";
      } else if (info.loader === "forge" || info.loader === "neoforge") {
        modSamples = ["create.jar", "jei.jar", "journeymap.jar"];
        for (const f of modSamples) {
          seedFiles[`mods/${f}`] = { size: 1843200 };
          content[id].push({ filename: f, relPath: `mods/${f}`, title: f.replace(".jar", ""), projectId: null, versionId: null, versionNumber: null, projectType: "mod", category: "mod", enabled: true, size: 1843200, iconUrl: null, tracked: false, installedAt: null });
        }
        seedFiles["config/example-common.toml"] = "enabled = true\n";
      }
      seedVfs(id, seedFiles, dirs);
      emit("install-progress", { serverId: id, percent: 100, stage: "done", message: "Existing server imported successfully", indeterminate: false });
      return { ...cfg };
    }
    case "inspect_mrpack": {
      const info = mockFramePack(args.path, null);
      return info;
    }
    case "create_backup": {
      const stamp = new Date().toISOString().slice(0, 19).split("-").join("").split(":").join("").split("T").join("").slice(0, 14);
      const b = { id: `${stamp}-${uid().slice(0, 4)}`, name: args.name || `Backup ${new Date().toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" })}`, filename: "", size: 0, createdAt: nowIso(), entries: 0, includes: [] };
      b.filename = `${b.id}.zip`;
      const fs = vfs[args.id] || { files: {} };
      const map = {};
      let entries = 0;
      let total = 0;
      for (const [f, v] of Object.entries(fs.files)) {
        const top = f.split("/")[0];
        if (["logs", "server.jar", "run.sh", "user_jvm_args.txt"].includes(top) || f.endsWith(".jar") || f.startsWith("world/")) {
          if (!f.startsWith("world/") && !["mods", "plugins", "config", "scripts", "world"].includes(top) && !["server.properties", "whitelist.json", "ops.json", "eula.txt", "README.txt"].includes(f)) continue;
        }
        if (top === "logs" || f.endsWith(".jar") || top === "run.sh") continue;
        map[top] = (map[top] || 0) + (typeof v === "string" ? new Blob([v]).size : v.size || 0);
        entries++;
      }
      total = Object.values(map).reduce((a, b) => a + b, 0);
      b.entries = Math.max(1, entries);
      b.size = Math.round(total * 0.42) + 12000;
      b.includes = Object.keys(map).sort();
      if (!b.includes.length) b.includes = ["world", "server.properties"];
      backups[args.id] = [b, ...(backups[args.id] || [])];
      return b;
    }
    case "list_backups":
      return [...(backups[args.id] || [])];
    case "restore_backup": {
      if (["starting", "running", "stopping"].includes(runtimes[args.id]?.status)) fail("Stop the server before restoring a backup");
      if (!(backups[args.id] || []).some((b) => b.id === args.backupId)) fail("Backup file not found");
      await sleep(500);
      return null;
    }
    case "delete_backup":
      backups[args.id] = (backups[args.id] || []).filter((b) => b.id !== args.backupId);
      return null;
    case "list_tasks":
      return [...(tasks[args.id] || [])];
    case "save_task": {
      const inp = args.task;
      const list = tasks[args.id] || [];
      const next = args.task.schedule === "daily" ? nextDaily(...(String(inp.time || "04:00").split(":").map(Number))) : nowSec() + Math.max(1, Number(inp.intervalMinutes) || 60) * 60;
      if (inp.id) {
        const idx = list.findIndex((t) => t.id === inp.id);
        if (idx === -1) fail("Task not found");
        list[idx] = { ...list[idx], name: inp.name, action: inp.action, value: inp.value || "", schedule: inp.schedule, intervalMinutes: inp.intervalMinutes, time: inp.time, enabled: !!inp.enabled, nextRun: next };
      } else {
        list.push({ id: uid(), name: inp.name, action: inp.action, value: inp.value || "", schedule: inp.schedule, intervalMinutes: inp.intervalMinutes, time: inp.time, enabled: !!inp.enabled, nextRun: next, lastRun: null, lastResult: null });
      }
      tasks[args.id] = list;
      return [...list];
    }
    case "delete_task":
      tasks[args.id] = (tasks[args.id] || []).filter((t) => t.id !== args.taskId);
      return [...tasks[args.id]];
    case "run_task_now": {
      const list = tasks[args.id] || [];
      const task = list.find((t) => t.id === args.taskId);
      if (!task) fail("Task not found");
      let success = true;
      let message = "";
      if (task.action === "backup") {
        const b = await mockInvoke("create_backup", { id: args.id, name: task.name });
        message = `Backup created (${b.name})`;
      } else if (task.action === "command") {
        try {
          await mockInvoke("send_command", { id: args.id, command: task.value });
          message = `Sent /${task.value}`;
        } catch (e) {
          success = false;
          message = e.message;
        }
      } else if (task.action === "restart" || task.action === "start") {
        message = task.action === "restart" ? "Server restarted" : "Server started";
        mockInvoke("restart_server", { id: args.id }).catch(() => {});
      } else if (task.action === "stop") {
        message = runtimes[args.id]?.status === "running" ? "Stop requested" : "Server was not running";
        mockInvoke("stop_server", { id: args.id }).catch(() => {});
      }
      task.lastRun = nowSec();
      task.lastResult = message;
      emit("task-ran", { serverId: args.id, taskId: task.id, name: task.name, success, message });
      return [...list];
    }
    // ---------------- Fable Cloud demo commands ----------------
    case "cloud_get_account":
      return cloudAccountView();
    case "cloud_create_workspace": {
      if (cloudAccount) fail("This PC is already connected to a workspace. Disconnect first in Cloud sync.");
      if (!/^https?:\/\//i.test(String(args.apiUrl || ""))) fail("The Cloud URL must start with https://");
      cloudAccount = {
        apiUrl: String(args.apiUrl).replace(/\/+$/, ""), workspaceId: "ws-demo", workspaceName: args.workspaceName || "Shared Minecraft",
        inviteCode: "FABLE234", deviceId: "dev-this", deviceName: args.deviceName || "My PC", deviceToken: "mock-token", createdAt: nowSec(),
      };
      cloudDevices = [
        { id: "dev-this", name: cloudAccount.deviceName, role: "admin", createdAt: nowSec(), lastSeen: nowSec() },
        { id: "dev-friend", name: "Windows-Friend", role: "member", createdAt: nowSec() - 86400 * 3, lastSeen: nowSec() - 3600 },
      ];
      seedCloudDemo();
      cloudEmitChanged();
      return cloudAccountView();
    }
    case "cloud_join_workspace": {
      if (cloudAccount) fail("This PC is already connected to a workspace. Disconnect first in Cloud sync.");
      if (!/^https?:\/\//i.test(String(args.apiUrl || ""))) fail("The Cloud URL must start with https://");
      const code = String(args.inviteCode || "").trim().toUpperCase();
      if (!["FABLE234", "DEMO1234"].includes(code)) fail("That invite code is not valid (demo codes: FABLE234 or DEMO1234).");
      cloudAccount = {
        apiUrl: String(args.apiUrl).replace(/\/+$/, ""), workspaceId: "ws-demo", workspaceName: "Shared Minecraft",
        inviteCode: "FABLE234", deviceId: "dev-this", deviceName: args.deviceName || "My PC", deviceToken: "mock-token", createdAt: nowSec(),
      };
      cloudDevices = [
        { id: "dev-friend", name: "Windows-Friend", role: "admin", createdAt: nowSec() - 86400 * 3, lastSeen: nowSec() - 3600 },
        { id: "dev-this", name: cloudAccount.deviceName, role: "member", createdAt: nowSec(), lastSeen: nowSec() },
      ];
      seedCloudDemo();
      cloudEmitChanged();
      return cloudAccountView();
    }
    case "cloud_get_workspace": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      return {
        workspace: { id: cloudAccount.workspaceId, name: cloudAccount.workspaceName, inviteCode: cloudAccount.inviteCode, ownerDeviceId: cloudDevices.find((d) => d.role === "admin")?.id || "dev-this", createdAt: cloudAccount.createdAt },
        device: cloudDevices.find((d) => d.id === cloudAccount.deviceId),
        devices: cloudDevices.map((d) => ({ ...d })),
      };
    }
    case "cloud_rotate_invite": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      if (cloudDevices.find((d) => d.id === cloudAccount.deviceId)?.role !== "admin") fail("Only the workspace admin can rotate the invite code");
      const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
      cloudAccount.inviteCode = Array.from({ length: 8 }, () => alphabet[Math.floor(Math.random() * alphabet.length)]).join("");
      cloudEmitChanged();
      return { id: cloudAccount.workspaceId, name: cloudAccount.workspaceName, inviteCode: cloudAccount.inviteCode, ownerDeviceId: cloudDevices.find((d) => d.role === "admin")?.id || "dev-this", createdAt: cloudAccount.createdAt };
    }
    case "cloud_revoke_device": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      if (cloudDevices.find((d) => d.id === cloudAccount.deviceId)?.role !== "admin") fail("Only the workspace admin can remove devices");
      if (args.deviceId === cloudAccount.deviceId) fail("You cannot remove the device you are using");
      cloudDevices = cloudDevices.filter((d) => d.id !== args.deviceId);
      cloudEmitChanged();
      return null;
    }
    case "cloud_sign_out": {
      cloudAccount = null;
      cloudDevices = [];
      cloudEmitChanged();
      return null;
    }
    case "cloud_overview": {
      if (!cloudAccount) return { account: null, links: [], servers: [], error: null };
      return { account: cloudAccountView(), links: cloudLinks.map(cloudLinkView), servers: cloudServers.map(cloudServerView), error: null };
    }
    case "cloud_publish_server": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      const srv = SERVERS.find((s) => s.id === args.serverId);
      if (!srv) fail("Server not found");
      if (cloudLinks.some((l) => l.serverId === srv.id)) fail("This server is already linked to the cloud.");
      const cloudId = `cloud-${srv.id}-${++cloudSeq}`;
      await cloudPhase(srv.id, cloudId, "publish", "scanning", "Hashing server files…", 0, 48, 0, 0);
      await cloudPhase(srv.id, cloudId, "publish", "uploading", "Uploading files (24 of 48)", 24, 48, 62_000_000, 124_000_000);
      await cloudPhase(srv.id, cloudId, "publish", "uploading", "Uploading files (48 of 48)", 48, 48, 124_000_000, 124_000_000);
      const now = nowSec();
      cloudServers.unshift({
        id: cloudId, name: srv.name, loader: srv.loader, loaderVersion: srv.loaderVersion, mcVersion: srv.mcVersion,
        headRevision: 1, currentSnapshotId: `snap-${cloudSeq}`, createdBy: cloudAccount.deviceId, createdAt: now, updatedAt: now,
        snapshotCount: 1, lock: null,
        latestSnapshot: { id: `snap-${cloudSeq}`, revision: 1, message: `Initial upload from ${cloudAccount.deviceName}`, sizeBytes: 124_000_000, fileCount: 48, createdBy: cloudAccount.deviceId, createdByName: cloudAccount.deviceName, createdAt: now, baseRevision: 0 },
      });
      cloudLinks.push({ serverId: srv.id, cloudServerId: cloudId, cloudName: srv.name, baseRevision: 1, state: "synced", lastSyncAt: nowIso(), lastError: null, checkoutPath: null, checkoutLevelName: null, checkoutAt: null, createdAt: nowIso() });
      await cloudPhase(srv.id, cloudId, "publish", "done", "Saved cloud revision 1", 48, 48);
      cloudEmitChanged();
      return cloudLinkView(cloudLinks[cloudLinks.length - 1]);
    }
    case "cloud_download_server": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      const remote = cloudServers.find((s) => s.id === args.cloudServerId);
      if (!remote) fail("Cloud server not found");
      if (cloudLinks.some((l) => l.cloudServerId === remote.id)) fail("This cloud server is already linked on this PC. Open it and press Sync now to get the latest revision.");
      await cloudPhase(null, remote.id, "download", "downloading", "Downloading world and mods (1 of 3)", 1, 3, 4_000_000, 15_000_000);
      await cloudPhase(null, remote.id, "download", "downloading", "Downloading world and mods (3 of 3)", 3, 3, 15_000_000, 15_000_000);
      let base = String(remote.name).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "server";
      let id = base, n = 2;
      while (SERVERS.some((s) => s.id === id)) id = `${base}-${n++}`;
      const port = suggestPort();
      const cfg = {
        id, name: remote.name, loader: remote.loader, loaderVersion: remote.loaderVersion || null, mcVersion: remote.mcVersion,
        javaPath: JAVA[1].path, javaMajor: 21, memoryMinMb: 2048, memoryMaxMb: 3072, port, eulaAccepted: true, jvmArgs: "",
        jarFile: "server.jar", launchKind: "jar", modpack: null, createdAt: nowIso(), lastStartedAt: null,
        autoStart: false, autoRestart: false, autoRestartDelaySecs: 10, notes: "Downloaded from Fable Cloud. This server stays synced with the cloud.",
      };
      SERVERS.push(cfg);
      runtimes[id] = { status: "stopped", pid: null, startedAt: null, players: [], exitCode: null };
      seedLogs(id, []);
      seedVfs(id, {
        "eula.txt": "eula=true\n",
        "server.properties": basicProperties(cfg),
        "plugins/essentialsx-2.21.0.jar": { size: 2245120 },
        "world/level.dat": { size: 184422 },
        "world/region/r.0.0.mca": { size: 8744112 },
        "server.jar": { size: 51437498 },
      }, ["plugins", "world", "world/region", "logs"]);
      content[id] = [];
      backups[id] = [];
      tasks[id] = [];
      cloudLinks.push({ serverId: id, cloudServerId: remote.id, cloudName: remote.name, baseRevision: remote.headRevision, state: "synced", lastSyncAt: nowIso(), lastError: null, checkoutPath: null, checkoutLevelName: null, checkoutAt: null, createdAt: nowIso() });
      await cloudPhase(id, remote.id, "download", "done", "Server downloaded — it will stay synced with the cloud.", 3, 3);
      cloudEmitChanged();
      return { ...cfg };
    }
    case "cloud_delete_remote_server": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      if (cloudLinks.some((l) => l.cloudServerId === args.cloudServerId)) fail("This cloud server is linked to a local server. Unlink it first.");
      cloudServers = cloudServers.filter((s) => s.id !== args.cloudServerId);
      cloudEmitChanged();
      return null;
    }
    case "cloud_server_detail": {
      const remote = cloudServers.find((s) => s.id === args.cloudServerId);
      if (!remote) fail("Cloud server not found");
      const snapshots = remote.latestSnapshot ? [{ ...remote.latestSnapshot }] : [];
      return { server: cloudServerView(remote), snapshots };
    }
    case "cloud_sync_now": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      const link = cloudLinks.find((l) => l.serverId === args.serverId);
      if (!link) fail("This server is not linked to the cloud.");
      if (link.state === "conflict") fail("This server changed both on this PC and in the cloud. Open Cloud sync and choose which copy to keep.");
      const remote = cloudServers.find((s) => s.id === link.cloudServerId);
      if (link.state === "needs_sync" && remote) {
        await cloudPhase(args.serverId, remote.id, "sync", "uploading", "Uploading changed files (1 of 1)", 1, 1, 4096, 4096);
        remote.headRevision = link.baseRevision + 1;
        remote.updatedAt = nowSec();
        if (remote.latestSnapshot) {
          remote.latestSnapshot = { ...remote.latestSnapshot, id: uid(), revision: remote.headRevision, message: `Changes from ${cloudAccount.deviceName}`, createdAt: nowSec(), baseRevision: link.baseRevision };
        }
        link.baseRevision = remote.headRevision;
      } else {
        await cloudPhase(args.serverId, link.cloudServerId, "sync", "checking", "Checking the cloud for changes…", 0, 0);
      }
      link.state = "synced";
      link.lastError = null;
      link.lastSyncAt = nowIso();
      await cloudPhase(args.serverId, link.cloudServerId, "sync", "done", `Synced to cloud revision ${link.baseRevision}`, 0, 0);
      cloudEmitChanged();
      return cloudLinkView(link);
    }
    case "cloud_resolve_conflict": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      const link = cloudLinks.find((l) => l.serverId === args.serverId);
      if (!link) fail("This server is not linked to the cloud.");
      const remote = cloudServers.find((s) => s.id === link.cloudServerId);
      if (args.keepMine) {
        await cloudPhase(args.serverId, link.cloudServerId, "sync", "uploading", "Uploading this PC's copy…", 1, 1, 8192, 8192);
        if (remote) {
          remote.headRevision = link.baseRevision + 1;
          remote.updatedAt = nowSec();
          if (remote.latestSnapshot) remote.latestSnapshot = { ...remote.latestSnapshot, id: uid(), revision: remote.headRevision, message: `Kept local copy from ${cloudAccount.deviceName}`, createdAt: nowSec(), baseRevision: link.baseRevision };
          link.baseRevision = remote.headRevision;
        } else {
          link.baseRevision += 1;
        }
      } else {
        await cloudPhase(args.serverId, link.cloudServerId, "sync", "downloading", "Downloading the cloud copy…", 1, 1, 8192, 8192);
        if (remote) link.baseRevision = remote.headRevision;
      }
      link.state = "synced";
      link.lastError = null;
      link.lastSyncAt = nowIso();
      await cloudPhase(args.serverId, link.cloudServerId, "sync", "done", `Resolved conflict — now at cloud revision ${link.baseRevision}`, 0, 0);
      cloudEmitChanged();
      return cloudLinkView(link);
    }
    case "cloud_unlink_server": {
      const link = cloudLinks.find((l) => l.serverId === args.serverId);
      if (!link) fail("This server is not linked to the cloud.");
      const remote = cloudServers.find((s) => s.id === link.cloudServerId);
      if (remote?.lock?.deviceId === cloudAccount?.deviceId) remote.lock = null;
      cloudLinks = cloudLinks.filter((l) => l.serverId !== args.serverId);
      cloudEmitChanged();
      return null;
    }
    case "cloud_detect_saves_dirs":
      return [...MOCK_SAVES];
    case "cloud_checkout_world": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      const link = cloudLinks.find((l) => l.serverId === args.serverId);
      if (!link) fail("This server is not linked to the cloud.");
      if (link.checkoutPath) fail("A singleplayer checkout is already active for this server.");
      if (link.state === "conflict") fail("Resolve the cloud conflict before checking out the world.");
      const remote = cloudServers.find((s) => s.id === link.cloudServerId);
      if (remote?.lock && remote.lock.deviceId !== cloudAccount.deviceId) fail(`Server is locked by ${remote.lock.deviceName} (${remote.lock.mode})`);
      await cloudPhase(args.serverId, link.cloudServerId, "checkout", "downloading", "Checking the cloud is up to date…", 0, 0);
      if (remote) remote.lock = { serverId: remote.id, deviceId: cloudAccount.deviceId, deviceName: cloudAccount.deviceName, mode: "edit", acquiredAt: nowSec(), expiresAt: nowSec() + 43200 };
      const srv = SERVERS.find((s) => s.id === args.serverId);
      link.checkoutPath = `${String(args.savesDir || "/home/demo/.minecraft/saves").replace(/\/+$/, "")}/${srv?.name || args.serverId}`;
      link.checkoutLevelName = "world";
      link.checkoutAt = nowSec();
      link.state = "checked_out";
      await cloudPhase(args.serverId, link.cloudServerId, "checkout", "done", "World copied to your singleplayer saves folder.", 0, 0);
      cloudEmitChanged();
      return cloudLinkView(link);
    }
    case "cloud_checkin_world": {
      if (!cloudAccount) fail("Fable Cloud isn't connected on this PC.");
      const link = cloudLinks.find((l) => l.serverId === args.serverId);
      if (!link || !link.checkoutPath) fail("There is no active singleplayer checkout for this server.");
      const remote = cloudServers.find((s) => s.id === link.cloudServerId);
      await cloudPhase(args.serverId, link.cloudServerId, "checkin", "uploading", "Uploading singleplayer world changes…", 1, 1, 12_000_000, 12_000_000);
      if (remote) {
        remote.headRevision = link.baseRevision + 1;
        remote.updatedAt = nowSec();
        if (remote.latestSnapshot) remote.latestSnapshot = { ...remote.latestSnapshot, id: uid(), revision: remote.headRevision, message: `World check-in from ${cloudAccount.deviceName}`, createdAt: nowSec(), baseRevision: link.baseRevision };
        if (remote.lock?.deviceId === cloudAccount.deviceId) remote.lock = null;
        link.baseRevision = remote.headRevision;
      } else {
        link.baseRevision += 1;
      }
      link.checkoutPath = null;
      link.checkoutLevelName = null;
      link.checkoutAt = null;
      link.state = "synced";
      link.lastError = null;
      link.lastSyncAt = nowIso();
      await cloudPhase(args.serverId, link.cloudServerId, "checkin", "done", `World checked in — cloud is now at revision ${link.baseRevision}`, 0, 0);
      cloudEmitChanged();
      return cloudLinkView(link);
    }
    case "cloud_cancel_checkout": {
      const link = cloudLinks.find((l) => l.serverId === args.serverId);
      if (!link || !link.checkoutPath) fail("There is no active singleplayer checkout for this server.");
      const remote = cloudServers.find((s) => s.id === link.cloudServerId);
      if (remote?.lock?.deviceId === cloudAccount?.deviceId && remote.lock.mode === "edit") remote.lock = null;
      link.checkoutPath = null;
      link.checkoutLevelName = null;
      link.checkoutAt = null;
      if (link.state === "checked_out") link.state = "synced";
      link.lastError = null;
      cloudEmitChanged();
      return cloudLinkView(link);
    }
    case "update_check": {
      const on = (() => {
        try { return localStorage.getItem("fable.demoUpdate") === "1"; } catch { return false; }
      })();
      if (!on) return null;
      return {
        version: "0.2.0",
        currentVersion: "0.1.0",
        notes: "What's new in Fable Servers 0.2.0\n\n• Standalone executables for Linux and Windows (no installers)\n• Built-in signed automatic updates\n• Fable Cloud sync with shared workspaces and hosting leases\n• Singleplayer world checkout & check-in\n• Various fixes and polish",
        date: nowIso(),
        sizeBytes: 24 * 1024 * 1024,
      };
    }
    case "update_install": {
      const total = 24 * 1024 * 1024;
      const chunks = 12;
      for (let i = 1; i <= chunks; i++) {
        const downloaded = Math.round((total * i) / chunks);
        emit("update-progress", {
          phase: "downloading",
          downloaded,
          total,
          progress: Math.round((i / chunks) * 100),
          message: "Downloading update…",
        });
        await sleep(90);
      }
      emit("update-progress", { phase: "installed", downloaded: total, total, progress: 100, message: "Update installed — restarting…" });
      await sleep(120);
      return { version: "0.2.0", restartHandled: false };
    }
    case "cloud_simulate_conflict": {
      const link = cloudLinks.find((l) => l.serverId === args.serverId);
      if (!link) fail("This server is not linked to the cloud.");
      link.state = "conflict";
      link.lastError = "This server changed both on this PC and in the cloud. Open Cloud sync and choose whether to keep this PC's copy or use the cloud copy.";
      cloudEmitChanged();
      return cloudLinkView(link);
    }
    default:
      fail(`Unknown demo command: ${cmd}`);
  }
}

function suggestPort() {
  const used = new Set(SERVERS.map((s) => s.port));
  let p = 25565;
  while (used.has(p)) p++;
  return p;
}

function parseProps(text) {
  const out = [];
  const seen = new Set();
  for (const raw of String(text || "").split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#") || line.startsWith("!")) continue;
    const idx = line.search(/[=:]/);
    const key = (idx === -1 ? line : line.slice(0, idx)).trim();
    const value = idx === -1 ? "" : line.slice(idx + 1).trim();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    out.push([key, value]);
  }
  return out;
}

function mockGameVersions(loader) {
  const v = (id, javaMin = 21, kind = "release", label = "Release") => ({ id, label, kind, javaMin });
  if (loader === "velocity") return [v("4.4.1", 25, "release", "Supported"), v("4.4.0", 25, "release", "Supported"), v("3.4.0-SNAPSHOT", 17, "release", "Supported")];
  if (loader === "waterfall") return [v("1.21", 17, "release", "Supported"), v("1.20", 17, "release", "Supported")];
  if (loader === "bungeecord") return [v("latest", 17, "release", "Latest build")];
  if (loader === "folia") return [v("1.21.4", 21), v("1.21.1", 21), v("1.20.6", 21), v("1.20.4", 17)];
  if (loader === "paper" || loader === "purpur" || loader === "fabric" || loader === "quilt") {
    return [v("26.4.1", 25), v("26.4", 25), v("1.21.11", 21), v("1.21.8", 21), v("1.21.4", 21), v("1.21.1", 21), v("1.20.6", 21), v("1.20.4", 17), v("1.20.1", 17), v("1.19.4", 17), v("1.18.2", 17), v("1.16.5", 8)];
  }
  if (loader === "neoforge") return [v("26.4.1", 25, "release", "NeoForge supported"), v("26.3", 25, "release", "NeoForge supported"), v("1.21.4", 21, "release", "NeoForge supported"), v("1.21.1", 21, "release", "NeoForge supported"), v("1.20.6", 21, "release", "NeoForge supported"), v("1.20.4", 17, "release", "NeoForge supported"), v("1.20.2", 17, "release", "NeoForge supported")];
  if (loader === "forge") return [v("1.21", 21, "release", "Forge supported"), v("1.20.6", 21, "release", "Forge supported"), v("1.20.4", 17, "release", "Forge supported"), v("1.20.2", 17, "release", "Forge supported"), v("1.20.1", 17, "release", "Forge supported"), v("1.19.4", 17, "release", "Forge supported"), v("1.18.2", 17, "release", "Forge supported"), v("1.16.5", 8, "release", "Forge supported"), v("1.12.2", 8, "release", "Forge supported")];
  // vanilla
  return [v("26.4.1", 25), v("26.4", 25), v("26.3", 25), v("1.21.11", 21), v("1.21.8", 21), v("1.21.4", 21), v("1.21.1", 21), v("1.20.6", 21), v("1.20.4", 17), v("1.20.1", 17), v("1.19.4", 17), v("1.18.2", 17), v("1.16.5", 8), v("1.12.2", 8), { id: "26.5-snapshot-1", label: "Snapshot", kind: "snapshot", javaMin: 25 }, { id: "1.21.12-pre1", label: "Snapshot", kind: "snapshot", javaMin: 21 }];
}

function mockBuilds(loader, mc) {
  const b = (id, label, stable = true) => ({ id, label, stable, recommendedJava: null });
  if (loader === "paper" || loader === "folia" || loader === "velocity" || loader === "waterfall") {
    const n = 278;
    return [b(String(n), `Build ${n} · Stable`), b(String(n - 1), `Build ${n - 1} · Stable`), b(String(n - 2), `Build ${n - 2} · Stable`), b("72", "Build 72 · Stable")];
  }
  if (loader === "purpur") return [b("2416", "Build 2416 · Latest"), b("2415", "Build 2415"), b("2414", "Build 2414"), b("2413", "Build 2413")];
  if (loader === "fabric") return [b("0.20.1", "Fabric Loader 0.20.1"), b("0.20.0", "Fabric Loader 0.20.0", false), b("0.19.5", "Fabric Loader 0.19.5"), b("0.16.10", "Fabric Loader 0.16.10")];
  if (loader === "quilt") return [b("0.31.0-beta.9", "Quilt Loader 0.31.0-beta.9", false), b("0.30.0", "Quilt Loader 0.30.0"), b("0.29.2", "Quilt Loader 0.29.2")];
  if (loader === "forge") return [b("51.0.33", `Forge ${mc}-51.0.33`), b("51.0.32", `Forge ${mc}-51.0.32`), b("47.4.32", `Forge ${mc}-47.4.32`), b("47.4.10", `Forge ${mc}-47.4.10`), b("47.4.0", `Forge ${mc}-47.4.0`)];
  if (loader === "neoforge") return [b(`${mc}.5`, `NeoForge ${mc}.5`), b(`${mc}.4`, `NeoForge ${mc}.4`), b(`${mc}.3`, `NeoForge ${mc}.3`), b(`${mc}.2`, `NeoForge ${mc}.2`), b(`${mc}.1`, `NeoForge ${mc}.1`)];
  if (loader === "bungeecord") return [b("latest", "Latest successful build")];
  return [b("latest", `Minecraft ${mc} (latest release)`)];
}

function mockFramePack(path, req) {
  const base = BASENAME(path || "modpack.mrpack").replace(/\.mrpack$/i, "").replace(/[-_]/g, " ");
  const raw = decodeURIComponent(String(path || ""));
  let name = base ? base.replace(/\b\w/g, (c) => c.toUpperCase()) : "Imported Modpack";
  if (/above|create/i.test(raw)) name = "Create: Above & Beyond";
  if (/better/i.test(raw)) name = "Better MC [FORGE]";
  return {
    name,
    versionId: "1.4.2",
    summary: "Imported Modrinth modpack with server-side mods, configs and overrides.",
    mcVersion: "1.21.1",
    loader: "neoforge",
    loaderVersion: "21.1.200",
    dependencies: { minecraft: "1.21.1", neoforge: "21.1.200" },
    fileCount: 142,
    serverFileCount: 96,
    hasOverrides: true,
    sizeBytes: 182_000_000,
  };
}

// Initialise demo state when the module is first imported.
initData();

// Demo-only hook used by the browser test harness (never available in Tauri builds).
if (typeof window !== "undefined") {
  window.__fableMockInvoke = mockInvoke;
}
