# Fable Servers

A local-first **Minecraft server manager** built with **Tauri 2, Svelte 5, Tailwind CSS and Rust**.
Create, run and manage Minecraft servers without touching a terminal — with first-class support for mods, plugins, modpacks, mod loaders, backups and scheduled automation.

![Dashboard](docs/screenshots/dashboard.png)

## Highlights

- **11 server platforms** — Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge, NeoForge, Velocity, Waterfall and BungeeCord.
- **One-click server creation wizard** — pick software → version/build → memory, Java, port and JVM flags → install with live progress.
- **Modrinth browser** — search, inspect and install mods, plugins, data packs, resource packs and server modpacks without leaving the app. Compatible versions are selected automatically and required dependencies are resolved and installed recursively.
- **Full `.mrpack` modpack support** — install from Modrinth or import a local `.mrpack` file. Fable reads the manifest, derives the right loader and Minecraft version, downloads only server-side files, verifies SHA-512/SHA-1 hashes, applies `overrides/` + `server-overrides/` and tracks mods for updates.
- **Import existing servers** — take over an already-created Minecraft server folder (Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge, NeoForge, Velocity, Waterfall or BungeeCord). Fable detects the loader, version, launch method, port, worlds and `eula.txt`, then moves or copies the folder into its managed server directory — no server jar, loader, world, mod or config is re-downloaded or rewritten.
- **Prism Launcher & ATLauncher import** — auto-detects installed instances, reads `instance.cfg` + `mmc-pack.json`/component patches (Prism) or `instance.json` (ATLauncher), identifies every mod jar on Modrinth by SHA-512, and **automatically removes client-only, duplicate and loader-incompatible mods**. A review step shows exactly what will be kept or left out, with per-mod overrides. Compatible mods and config folders are copied into a new server with full update tracking.
- **Installed content manager** — enable/disable files (`.disabled`), update checks against Modrinth by SHA-512 hash, per-item updates, bulk updates, local file import with automatic Modrinth identification, and native file pickers for uploads/downloads.
- **Live console** — colour-coded output, output filter, auto-scroll lock, quick commands, command history (↑/↓), copy/clear view, plus quick-command chips and keyboard history.
- **Performance overview** — live CPU/RAM graphs, uptime, PIDs, player list, disk usage breakdown, quick player moderation and one-click backups.
- **Guided `server.properties` editor** — 62 documented options grouped into categories with search, “changed only” filter, per-field reset, raw file mode and validation.
- **Players tab** — online players with OP/DeOP/Kick/Ban, whitelist management with master switch, operators, banned players and banned IPs (backed by the real JSON files and console commands).
- **File manager** — browse, upload, download, create, rename, delete and edit text/config files up to 2 MB in a built-in editor with unsaved-change tracking.
- **Backups** — zip archives of worlds, mods, plugins, configs and root settings. Restore automatically creates a safety backup first. Server pause/flush/resume around backups of running servers.
- **Automation** — scheduled backups, restarts, starts, stops and console commands with interval or daily schedules, “Run now”, pause toggles and last-run status.
- **Launch behaviour** — per-server Java runtime selection, Java requirement checks, Aikar/ZGC/proxy JVM flag presets, custom JVM args, start-with-app and restart-after-crash options.
- **SQLite persistence** — servers, installed-content manifests, scheduled tasks, backup records and cloud link/account state live in a single normalized SQLite database (`fable.db`) with WAL mode, foreign keys and cascading deletes — not JSON metadata files. Older JSON-based installations are migrated automatically once.
- **Automatic desktop updates** — releases are signed standalone executables for Linux and Windows (no `.deb`/`.rpm`/AppImage/installers). Installed copies check `latest.json` shortly after launch, show a popup with version + release notes and an **Install & restart** button, verify the new executable's signature, replace themselves and restart. Settings → App updates has **Check for updates**.
- **Fable Cloud sync & host hand-off** — optional shared Cloudflare workspace (Worker + D1 + R2) for you and a friend. Download a server on another PC and it stays **forced-synced**: hosting requires internet + a hosting lease, changes upload on stop and periodically while running, conflicts are never overwritten silently, and a world can be checked out for singleplayer play and checked back in.
- **Local-first, optional cloud** — without a workspace everything is local to your app data folder and no telemetry is sent anywhere. Online calls go directly to the official sources (Mojang, PaperMC, Purpur, Fabric, Quilt, Forge, NeoForge and Modrinth), GitHub Releases for app updates, and your own Cloudflare Worker when you enable Cloud sync.

| Create server wizard | Server overview |
| --- | --- |
| ![Wizard](docs/screenshots/create-wizard.png) | ![Overview](docs/screenshots/server-overview.png) |

| Discover content (Modrinth) | Properties editor |
| --- | --- |
| ![Discover](docs/screenshots/discover.png) | ![Properties](docs/screenshots/properties.png) |

| Launcher instance import (Prism / ATLauncher) | Review & auto-cleaned mods |
| --- | --- |
| ![Launcher import](docs/screenshots/launcher-import.png) | ![Mod review](docs/screenshots/launcher-review.png) |

| Import existing server | Choose move or copy |
| --- | --- |
| ![Existing server detection](docs/screenshots/existing-server.png) | ![Existing server configure](docs/screenshots/existing-server-configure.png) |

| Fable Cloud workspace | Cloud sync on a server |
| --- | --- |
| ![Cloud sync](docs/screenshots/cloud-sync.png) | ![Server cloud card](docs/screenshots/cloud-overview.png) |

| Desktop update popup | |
| --- | --- |
| ![Update popup](docs/screenshots/update-popup.png) | |

## Tech stack

| Layer | Technology |
| --- | --- |
| Desktop shell | Tauri 2 (Rust backend, WebKitGTK/WebView2/WKWebView frontend) |
| UI | Svelte 5 (legacy component syntax) + Vite 6 |
| Styling | Tailwind CSS 3, Inter Variable + JetBrains Mono bundled locally |
| Icons | lucide-svelte |
| Markdown | marked + DOMPurify (sanitised Modrinth descriptions/changelogs) |
| Backend | Rust, Tokio, reqwest (rustls), rusqlite (bundled SQLite), zip, sha2/sha1, sysinfo, chrono, uuid |
| Native integrations | tauri-plugin-dialog, tauri-plugin-opener, tauri-plugin-process (relaunch) |
| App updater | Custom Rust updater (`src-tauri/src/updater.rs`) + `minisign-verify` / `base64`; signed standalone executables on GitHub Releases |
| Cloud backend | Cloudflare Worker (TypeScript), D1 (SQLite metadata), R2 (content-addressed blobs + manifests), Cloudflare CLI (`cf`) |
| Releases | GitHub Actions runs `tauri build` (executable only via `bundle.active: false`), signs executables with `tauri signer sign`, publishes a GitHub Release with the executables + `latest.json` |

## Getting started

### Prerequisites

- **Node.js 20+** and npm
- **Rust stable** (edition 2021)
- **Tauri 2 system dependencies** for your OS — see the [Tauri prerequisites guide](https://tauri.app/start/prerequisites/). On Debian/Ubuntu/Fedora you need GTK 3, WebKitGTK 4.1, libsoup 3 and related build tools.
- A **Java runtime** for the Minecraft versions you want to run. Fable auto-detects Java from `PATH`, `JAVA_HOME`, `/usr/lib/jvm`, SDKMAN, `~/.jdks` and common Windows/macOS locations. A custom Java path can also be set per server.
  - Minecraft 26.x → Java 25
  - 1.20.5 – 1.21.x → Java 21
  - 1.18 – 1.20.4 → Java 17
  - 1.17 → Java 16, older versions → Java 8

### Run the desktop app

```bash
npm install
npm run app:dev      # development: starts Vite + Tauri window
npm run app:build    # production standalone executable via `tauri build` (bundle.active is false)
```

### Build the frontend only

```bash
npm run build
npm run preview
```

### Browser preview mode (no desktop window)

Running `npm run dev` and opening the Vite URL in a normal browser uses a small **in-browser demo backend** (`src/lib/mock.js`) with sample servers, a virtual file system and simulated processes. Real Modrinth searches still work because the Modrinth API allows browser CORS. This mode exists so the UI can be reviewed and tested without launching the desktop shell; it does **not** start real Java processes or download server files.

### Tests

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run build
```

The Rust unit tests (45 at the time of writing) cover path safety, filename sanitising, ANSI stripping, Java requirements, version comparison, properties parsing/serialising, NeoForge/Forge version mapping, `.mrpack` manifest parsing and loader detection, content compatibility rules, SQLite persistence (round-trips, cascade deletes, no-JSON-metadata assertions, one-time legacy JSON migration), launcher import (Prism/ATLauncher metadata parsing, custom game dirs, loader detection, filename heuristics, client-only/duplicate/wrong-loader classification, jar metadata reading and copy/apply behaviour), existing-server import (log parsing, Paper/Fabric/Forge/NeoForge/proxy detection, `run.sh`/`start.sh` auto-detection, manual startup-script selection and validation, generic-JAR fallback, property updates and recursive folder copy with executable permissions), cloud snapshot helpers (transient-file exclusions, SHA-256 scanning + hash cache, manifest cache round-trip, launch-script selection), and the executable updater's signature + version-binding verification against a real Tauri-signed fixture.

The Cloudflare Worker has its own end-to-end smoke test that exercises workspaces, invites, blob upload/download, snapshot commits, stale-base conflicts, hosting/edit leases, device revocation and cleanup against the local dev server from `cf dev` (local D1/R2 simulation, no Cloudflare account needed):

```bash
cd cloudflare
npm install
npm run typecheck
npm run db:migrate:local
npm run dev        # terminal 1: local Worker on http://127.0.0.1:8787
node test-smoke.mjs # terminal 2
```

The browser preview harness is also used to verify the Cloud page, downloads, checkout/check-in, conflict resolution, publish, update popup, scrolling and the absence of console errors without opening a Tauri window.

## How it's organised

```text
.
├── src/                         # Svelte frontend
│   ├── App.svelte               # Layout, routing, overlays
│   ├── app.css                  # Tailwind layers + component classes
│   ├── lib/
│   │   ├── api.js               # Typed invoke wrappers, events, native dialogs
│   │   ├── stores.js            # Reactive app state, routing, polling, toasts
│   │   ├── loaders.js           # Loader metadata + compatibility/search rules
│   │   ├── properties.js        # 62-option server.properties catalogue
│   │   ├── mock.js              # Demo backend for browser-only preview (incl. Cloud + update demo)
│   │   ├── cloudStore.js        # Cloud overview/workspace/progress stores + event binding
│   │   ├── updater.js           # Tauri updater wrapper + demo-mode update simulation
│   │   └── components/          # Sidebar, wizard, Modrinth browser, UpdatePopup, dialogs, …
│   └── views/
│       ├── Dashboard.svelte
│       ├── Discover.svelte
│       ├── AppSettings.svelte
│       ├── Cloud.svelte         # Workspace, remote servers, publish/download, checkout UI
│       ├── ServerView.svelte
│       └── server/              # Console, Files, Properties, Players, Backups, …
├── src-tauri/
│   ├── tauri.conf.json          # bundle.active = false, bundle.targets = "all" → executable only
│   ├── capabilities/default.json
│   └── src/
│       ├── lib.rs               # Tauri setup, command registration, auto-start, scheduler
│       ├── state.rs             # AppState, runtime registry, SQLite connection handle
│       ├── db.rs                # SQLite schema, queries, cascades, legacy JSON migration
│       ├── servers.rs           # Process lifecycle, logs, stats, create/update/delete
│       ├── loaders.rs           # Version/build APIs + loader installers
│       ├── java.rs              # Java detection and probing
│       ├── modrinth.rs          # Modrinth API client
│       ├── content.rs           # Installed content, dependencies, updates, manifest
│       ├── modpacks.rs          # .mrpack inspection, staging, apply/overrides
│       ├── launcher_import.rs   # Prism/ATLauncher instance detection, mod filtering, import
│       ├── existing_server.rs   # Existing server-folder detection and move/copy import
│       ├── files.rs             # Safe file browser operations
│       ├── properties.rs        # server.properties parsing/writing
│       ├── backups.rs           # Zip backups, restore, exports, task scheduler
│       ├── cloud.rs             # Fable Cloud client: workspaces, snapshots, leases, sync, checkout
│       ├── updater.rs           # Standalone-executable updater: GitHub manifest, download, signature verify, self-replace
│       ├── util.rs              # Path safety, hashing, downloads, events, versions
│       └── models.rs            # Shared serde models
├── cloudflare/                  # Fable Cloud backend (deploy separately)
│   ├── src/index.ts             # Worker API (workspaces, servers, blobs, snapshots, locks)
│   ├── migrations/0001_init.sql # D1 schema
│   ├── cloudflare.config.ts     # Typed cf config: Worker entrypoint + D1/R2 bindings
│   ├── scripts/                 # D1 UUID lookup / cf output parsers used by npm scripts + setup
│   ├── setup-cloudflare.sh      # One-time Cloudflare provisioning + deploy script (cf)
│   └── test-smoke.mjs           # End-to-end Worker smoke test
├── .github/workflows/release.yml# Signed standalone executables + GitHub Release + latest.json
├── scripts/release.sh           # Bump version, commit, tag, push → triggers release
├── docs/screenshots/
└── package.json / vite.config.js / tailwind.config.js
```

## Supported server software

| Loader | Source | Launch method | Notes |
| --- | --- | --- | --- |
| Vanilla | Mojang version manifest | `java -jar server.jar` | Hardware Java version requirement check |
| Paper | PaperMC Fill v3 API | `java -jar server.jar` | Build picker, SHA-256 checksum verification |
| Purpur | Purpur API | `java -jar server.jar` | Build picker |
| Folia | PaperMC Fill v3 API | `java -jar server.jar` | Region-threaded Paper fork; plugin search requires Folia-compatible plugins |
| Fabric | Fabric Meta API | `java -jar server.jar` (Fabric launcher jar) | Exact loader version picker |
| Quilt | Quilt Meta API | `java -jar quilt-server-launch.jar` | Official Quilt installer runs headlessly with `--download-server` |
| Forge | Forge Maven + installer | `bash run.sh` / `run.bat` (or legacy jar) | Installer runs `--installServer`; selected Java is forced via child `PATH` |
| NeoForge | NeoForge Maven + installer | `bash run.sh` / `run.bat` (or legacy jar) | Version → Minecraft mapping handled for legacy and 26.x schemes |
| Velocity | PaperMC Fill v3 API | `java -jar server.jar` | Proxy; uses `end` to stop |
| Waterfall | PaperMC Fill v3 API | `java -jar server.jar` | Proxy; uses `end` to stop |
| BungeeCord | md-5 CI | `java -jar server.jar` | Proxy; uses `end` to stop |

## Feature details

### Creating and running servers

- Every server gets its own folder under the app data directory for its game files. Fable's own metadata (server configuration, content manifest, tasks and backup records) is stored in the SQLite database `<app data>/fable.db`; no Fable JSON metadata files are written.
- Creating a server writes `eula.txt` (only after the EULA checkbox is accepted) and a sensible `server.properties`, preserving pack overrides while enforcing the chosen port.
- Ports are suggested automatically (first free port from 25565), checked against existing servers and validated before launch.
- Starting checks that the selected Java exists and meets the version's requirement, and that the port is free, before spawning the process.
- Console output is captured from stdout and stderr, ANSI-stripped, kept in a 4,000-line ring buffer, mirrored to `.fable/console.log` and emitted to the UI in real time.
- Player joins/leaves and the `Done (…)! For help` readiness line are parsed from logs to drive online status, player counts and the Players tab.
- Stop sends `stop` (or `end` for proxies), Force kill terminates the process, Restart performs a graceful stop (falling back to kill after 30 seconds) and starts again.
- Optional auto-start on app launch and auto-restart after non-zero exits (with configurable delay, crash-loop friendly) are handled by the Rust backend, not the UI.

### Mods, plugins & content

- Content directories are chosen by type: `mods/`, `plugins/`, `resourcepacks/` and `<level-name>/datapacks/`.
- Compatibility rules:
  - Mods: Fabric, Quilt (Fabric + Quilt mods), Forge, NeoForge
  - Plugins: Paper, Purpur, Folia (Folia-only), Velocity, Waterfall, BungeeCord
  - Data packs & resource packs: all non-proxy servers
- Search facets use loader OR-groups (e.g. Paper + Spigot + Bukkit, Quilt + Fabric, Waterfall + BungeeCord) so relevant results are not missed.
- The Modrinth detail drawer renders sanitised Markdown, lists versions with compatibility markers, shows required dependency counts, lets you pick any specific version (including “Install anyway” for incompatible ones) and shows installed state/version switching.
- Installation downloads the primary file, verifies SHA-512, removes old files from the same project and recursively installs required dependencies. Optional, incompatible and embedded dependencies are skipped.
- The `content_entries` table in `fable.db` tracks project ID, version ID, title, icon, filename and relative path per server. Untracked jars are still listed and can be toggled/removed/updated.
- Update checks hash files locally and call Modrinth's `/version_files/update` endpoint with the server's loader(s) and game version; updates replace the old file, install dependencies and keep the manifest current.

### Modpacks

- Supports **Modrinth modpack** creation from the wizard/Discover page and **local `.mrpack` import** from the dashboard.
- The pack's `modrinth.index.json` decides the actual loader tag and version (`fabric-loader`, `quilt-loader`, `forge`, `neoforge`) and Minecraft version, even if those differ from what was selected to get there.
- Only files whose `env.server` is not `unsupported` are downloaded. `overrides/` are extracted first, then `server-overrides/` so server overrides win.
- Downloaded mod jars are looked up on Modrinth (by SHA-512) so modpack content participates in update tracking.
- `.fable/`, `eula.txt` and path-escaping entries are protected during extraction.

### Importing an existing server folder

Already have a server running from another launcher, a hosting panel backup, a ZIP you extracted yourself or an old machine? Use **Dashboard → Import server** (or New Server → **Existing server**).

**What Fable detects**

- **Forge / NeoForge** — `libraries/net/minecraftforge/forge/<version>`, `libraries/net/neoforged/neoforge/<version>` or `libraries/net/neoforged/forge/<version>`, plus auto-detected launch scripts: `run.sh` / `start.sh` on Linux & macOS and `run.bat` / `start.bat` / `run.cmd` / `start.cmd` on Windows (or legacy Forge/NeoForge JARs).
- **Fabric / Quilt** — `libraries/net/fabricmc/fabric-loader/<version>` or `libraries/org/quiltmc/quilt-loader/<version>`, the launcher JAR (`fabric-server-launch.jar`, `fabric-server-mc.*-launcher*`, `quilt-server-launch.jar`) and `install.properties` inside Fabric launcher JARs.
- **Paper / Purpur / Folia / Vanilla** — server JAR names and contents (`version.json`, manifest main class `io.papermc.paperclip.Main`, `net.minecraft.*`, `net.minecraft.bundler.Main`). Paperclip JARs are shared between forks, so Fable also reads `logs/latest.log` (e.g. “This server is running Purpur version …”) and the filename to pick the right fork; if it remains ambiguous it defaults to Paper and shows a warning.
- **Velocity / Waterfall / BungeeCord** — JAR names/manifests and logs; proxies are launched without `nogui` and stopped with `end`.
- **Fallbacks** — `logs/latest.log` is parsed for startup lines, ModLauncher `--fml.*` arguments and Fabric/Quilt loader lines. If the software still cannot be identified but a launchable JAR exists, Fable imports it as a generic JAR launch and warns you. Empty folders and folders without a launchable JAR/script are rejected with a clear reason.
- **Manual startup script selection** — if neither `run.sh`/`start.sh` (nor the Windows equivalents) nor a launch JAR is found, Fable lists the root `.sh` / `.bat` / `.cmd` / `.command` scripts it can see (for example `launch.sh`, `start-server.sh`) as one-click choices and offers **Select startup script…** to browse for any script inside the folder, including in subfolders. The selected script becomes the launch command (`run_script`), and its identity is stored in the server config and notes. You can also override the auto-detected launch target on an already-supported folder with **Use startup script…** and return to automatic detection with **Auto**. Selections are validated to be existing `.sh`/`.bat`/`.cmd`/`.command` files inside the server folder.
- Also read: `server.properties` (port, MOTD, max players, level-name), `eula.txt`, mod/plugin jar counts, worlds, total folder size, and the detected evidence list shown in the UI.

**Move or copy — your choice**

- **Move into Fable (recommended)** — renames the folder into Fable's managed `servers/<id>/` directory. Instant on the same drive and uses no extra disk space. If the target is on another filesystem the import fails cleanly and asks you to choose Copy.
- **Copy folder** — recursively copies every file into Fable's server directory, preserving executable permissions on scripts and recreating symlinks on Unix, and leaves the original folder untouched. Uses extra disk space equal to the server size.
- Before importing, Fable checks that the existing server's port is free (so a running server is not modified underneath you) and refuses folders inside Fable's own data directory. On failure the move/copy is rolled back.

**What is preserved / validated**

- Every world, mod, plugin, config, library, launcher file and unknown extra file in the folder is preserved byte-for-byte. Nothing is downloaded or reinstalled.
- Only two things are touched: `server.properties` gets the port you chose in the configure step (preserving comments and all other lines), and `eula.txt` is set to `eula=true` after you accept the EULA checkbox (pre-checked if the existing server had already accepted it).
- Memory, Java runtime, JVM flags, auto-start/auto-restart and notes are stored in SQLite for Fable's launch command. Forge/NeoForge `run.sh`/`run.bat` servers continue to use their scripts (Fable updates `user_jvm_args.txt` at launch with the configured heap and flags).
- Existing mods and plugins appear in the Content tab as local files. Use **Check updates** there to identify them on Modrinth by hash and track future updates.
- The notes field records the original folder path and the detection evidence; worlds are never copied out or modified.

### Importing Prism Launcher & ATLauncher instances

Fable can turn a modded client instance into a dedicated server — without manually pruning rendering mods, shaders helpers or duplicate jars.

**Where instances are found**

- **Prism Launcher**: `~/.local/share/PrismLauncher/instances`, the Flatpak path `~/.var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances`, Snap, macOS `~/Library/Application Support/PrismLauncher/instances`, Windows `%APPDATA%\PrismLauncher\instances` and Scoop's persist folder. Both `.minecraft` and `minecraft` game directories are supported, plus an `OverrideGameDir`/`GameDir` in `instance.cfg`.
- **ATLauncher** (portable): common `~/ATLauncher/Instances`, `~/.local/share/ATLauncher/Instances`, `~/.ATLauncher/Instances`, macOS `Library/Application Support/ATLauncher/Instances` and Windows `%APPDATA%`/`%LOCALAPPDATA%` locations. Both the modern direct layout (`mods/`, `config/` inside the instance) and older `minecraft/` layouts are handled.
- **Custom locations**: use **Browse folder…** and pick an individual instance folder, its game directory, an `instances/` collection folder, or a launcher root folder containing `instances/`. Fable detects the format automatically.

**Loader detection**

- Prism: `mmc-pack.json` components (`net.minecraft`, `net.fabricmc.fabric-loader`, `org.quiltmc.quilt-loader`, `net.minecraftforge`, `net.neoforged`) with `patches/*.json` as a fallback.
- ATLauncher: `instance.json` → `id` (Minecraft version) and `launcher.loaderVersion` (`Fabric`, `Quilt`, `Forge`, `NeoForge`, or vanilla). Forge `1.20.1-47.x` style versions are normalised to the build id.
- Unsupported loaders such as Legacy Fabric, LiteLoader or OptiFine-only instances are shown as unsupported with the reason instead of being imported incorrectly.

**Automatic mod cleanup (reviewable)**

Every `.jar` in the instance's `mods/` folder is hashed (SHA-512) and looked up via Modrinth's `/version_files` endpoint. Project details then supply the Modrinth client/server side flags. Fable removes:

1. **Client-only mods** — Modrinth marks `server_side: unsupported` (e.g. Sodium, Iris, Rubidium, Mod Menu, ImmediatelyFast). These are the mods most likely to crash or waste memory on a dedicated server.
2. **Duplicate mods** — multiple jars for the same Modrinth project, or the same local mod id read from `fabric.mod.json` / `quilt.mod.json` / `META-INF/mods.toml` / `neoforge.mods.toml`. The newest copy is kept, older copies are left out.
3. **Loader-incompatible jars** — a build whose Modrinth loaders do not match the instance's loader (e.g. a Fabric API jar in a Forge instance), or any mod in a vanilla instance, or a non-mod file in `mods/`.

When Modrinth cannot identify a jar, Fable falls back to token-based client-only filename heuristics (e.g. `EntityCulling`, `sodium-extra`, `mouse-tweaks`). Anything still unknown is **kept as unverified** rather than silently deleted. If Modrinth is unreachable, the review lists a warning and only filename heuristics are applied.

The **Review mods** step shows every jar with its decision, reason, Modrinth verification state, size and file name. You can filter to kept/left-out mods, search, toggle any individual mod, **Reset auto selection** or **Keep all**, and the counts update live. The selection is sent to the backend as an explicit allow-list, so what you see is exactly what gets copied.

**What gets copied**

- Only the mods whose switches are on go into the server's `mods/` folder. Identified mods are recorded in the SQLite `content_entries` manifest, so the Content tab can check/apply updates later; unidentified mods are shown as local files.
- Existing server-relevant folders are copied recursively: `config/`, `defaultconfigs/`, `kubejs/`, `scripts/`. Client worlds (`saves/`), `resourcepacks/`, `shaderpacks/`, `options.txt`, logs and screenshots are never copied.
- The loader and Minecraft version come from the instance metadata; the server software is installed with the normal download/installer pipeline, then the mods and configs are copied, and finally `eula.txt` + `server.properties` are written. The generated import plan is a temporary file under `.fable/` and is deleted after the import.
- Imported servers are labelled **Imported from Prism Launcher** or **Imported from ATLauncher** in the dashboard, overview and settings, and the server notes record how many client-only/duplicate/loader-incompatible mods were removed (unless you wrote your own notes first).

### Backups

- Backups are standard zip files in `<server>/backups/`. Their metadata (name, size, timestamps, included folders) is stored in the `backups` and `backup_includes` SQLite tables — there are no JSON sidecar files. Archives can be opened with any zip tool, and zip files copied into `backups/` manually are adopted into the database automatically.
- Included: worlds, mods, plugins, configs, scripts, data/resource packs, `server.properties`, whitelist/ops/ban lists and other root configuration. Excluded: server jars, `libraries/`, `versions/`, caches, logs, crash reports, previous backups and `.fable/`.
- Backing up a running server sends `save-off` + `save-all flush`, waits 1.3 s, builds the archive on a blocking thread and sends `save-on`.
- Restoring requires the server to be stopped and automatically creates a safety backup first. Files created after the backup are left untouched; matching files are overwritten.

### Automation

- Task types: **backup**, **restart**, **start**, **stop**, **console command**.
- Schedules: repeat every N minutes (1 minute – 7 days) or daily at `HH:MM` in the computer's local timezone.
- A backend loop evaluates tasks every 15 seconds while Fable is open. Overdue tasks run once shortly after launch. `last_run`, `last_result` and `next_run` are persisted per server.
- Manual “Run now” executes the same action path as the scheduler and reports the result via a toast/event.

## Automatic desktop updates (GitHub Releases)

Releases are **single standalone executables** — one for Linux x86_64 and one for Windows x86_64. No `.deb`, `.rpm`, AppImage, MSI or installer is produced. The release contains just:

- `Fable.Servers-<version>-linux-x86_64`
- `Fable.Servers-<version>-windows-x86_64.exe`
- `latest.json` (version, release notes and, per platform, download URL + minisign signature)

The updater endpoint is:

```text
https://github.com/FableRift/FableServersMC/releases/latest/download/latest.json
```

How it works:

- `src-tauri/src/updater.rs` implements the updater in Rust (the Tauri updater plugin is not used because it only installs bundle formats). It fetches `latest.json`, compares the announced version with the running app version, picks the asset for the current platform, streams the new executable while emitting `update-progress` events, and verifies the minisign signature with the public key embedded in `updater.rs`.
- Every signature is created with `npx tauri signer sign --app-version <version>`; the updater rejects signatures that don't match the announced version in addition to verifying the payload itself.
- The **public key** is embedded in `src-tauri/src/updater.rs`; the **private key** and password live outside the repository at `~/.config/fable-servers/updater.key` and `~/.config/fable-servers/updater.password` and are stored as GitHub Actions secrets (`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Never commit the private key.
- `src-tauri/tauri.conf.json` uses `"bundle": { "active": false, "targets": "all" }` — the same pattern as the other Fable Tauri apps (FableApp, FableLauncherMC, FableImageGenerator). `targets` stays `"all"`, but because `bundle.active` is `false`, `tauri build` only compiles the executable and generates no `.deb`, `.rpm`, AppImage, MSI or NSIS bundles.
- Pushing a version tag (`v0.1.1`, …) triggers `.github/workflows/release.yml`. Build jobs run `npm run tauri build` on `ubuntu-22.04` and `windows-latest`, copy the executables (`src-tauri/target/release/fable-servers` and `fable-servers.exe`) to the release asset names, sign them and upload them as workflow artifacts. The publish job downloads both artifacts, generates `latest.json` from the signatures, and creates (or updates) the GitHub Release with just the two executables + `latest.json`.
- Installed apps silently check about 3.5 seconds after launch. When a newer version exists, `UpdatePopup.svelte` shows the version, current version, release notes, **Later** and **Install & restart** with download progress. **Settings → App updates** shows the current version, status, **Check for updates**, and in the browser preview only **Preview popup** (which simulates an update).
- Installing: after verifying the signature, the updater checks running servers. Local running servers are stopped gracefully first; cloud-linked running servers must already be stopped so their worlds finish syncing. It then replaces the executable:
  - **Linux:** writes the new binary next to the current one (with executable permissions) and atomically renames it over the old file, then relaunches. The executable must live in a writable folder (for example your home folder or a local `apps/` folder).
  - **Windows:** renames the running `.exe` to `.old`, renames the new `.exe` into place, then relaunches; the `.old` file is cleaned up on next start. If Windows refuses the rename, a small `cmd` helper waits for the app to exit, swaps the files and starts the new version.
- **Permissions:** keep the executable somewhere your user can write. Updates from a read-only location fail with an explanatory error in the popup.
- On Windows, SmartScreen may still warn the first time you run an unsigned executable; the Tauri signing signature protects the update channel itself, not the initial download's OS reputation.

### Publishing a new version

```bash
# bump version in package.json, tauri.conf.json and Cargo.toml, commit, tag and push
scripts/release.sh 0.1.1

# optional: watch the GitHub Actions run
gh run watch
```

Once the release job finishes, apps running an older version will offer the update on their next launch (or immediately via Settings → Check for updates). If the updater key is ever lost, generate a new keypair (`npx tauri signer generate -w ~/.config/fable-servers/updater.key`), update `UPDATE_PUBKEY` in `src-tauri/src/updater.rs` and the GitHub secrets, and publish one manual release.

## Fable Cloud sync (shared workspaces & host hand-off)

This is a shared, cloud-backed server setup for two (or a few) PCs — not a 24/7 cloud-hosted Minecraft server. One PC hosts whenever someone plays; the other can download the whole server and take over hosting later, or check out the world into singleplayer and upload the changes back.

### Components

| Piece | Where | What it does |
| --- | --- | --- |
| Cloudflare Worker API | `cloudflare/src/index.ts` | Workspace/device auth (bearer device tokens, only SHA-256 stored), cloud server registry, snapshot commits, blob upload/download, hosting/edit leases. |
| D1 | `cloudflare/migrations/0001_init.sql` | `workspaces`, `devices`, `cloud_servers`, `snapshots`, `locks`, `blobs` (workspace-scoped). |
| R2 | bucket binding `BLOBS` | Content-addressed file blobs (`<workspace>/blobs/<sha256>`) and per-revision JSON manifests (`<workspace>/manifests/<server>/<rev>-<id>.json`). |
| Desktop sync engine | `src-tauri/src/cloud.rs` | Snapshot scanning/hashing, delta upload/download, forced-sync rules, hosting/edit lease handling, stop/periodic sync, conflict resolution, checkout/check-in. |
| UI | `src/views/Cloud.svelte`, Overview cloud card | Workspace setup/join, invite code and device management, remote server list, download/publish, sync progress, conflict resolution, singleplayer checkout/check-in. |

### Deploying the Cloudflare backend (one-time)

Prerequisites: a Cloudflare account with R2 enabled (free tier is fine) and a `cf` login.

```bash
cd cloudflare
npm install
npx cf auth login                  # interactive browser/device OAuth — required once per machine
./setup-cloudflare.sh              # creates D1 + R2, applies migrations, builds + deploys the Worker
```

`setup-cloudflare.sh` uses the Cloudflare CLI (`cf`, the recommended default CLI):

1. `cf d1 create --name fable-cloud` — and if the database already exists, `cf d1 list --name fable-cloud` — then writes the returned database UUID into `cloudflare.config.ts` (`worker.env.DB.id`).
2. `cf r2 buckets create --name fable-cloud-blobs`.
3. `cf d1 migrations apply <DATABASE_ID> --dir migrations` (D1 migrations use the UUID, not the database name).
4. `cf deploy`, which builds and deploys the Worker.

The deploy output prints the public `https://fable-cloud.<subdomain>.workers.dev` URL. Paste that URL into **Cloud sync** in Fable on both PCs. `cf` keeps its own credentials (`cf auth login` is separate from Wrangler's login).

Manual equivalent:

```bash
npx cf d1 create --name fable-cloud          # put result.uuid into cloudflare.config.ts (worker.env.DB.id)
npx cf r2 buckets create --name fable-cloud-blobs
npx cf d1 migrations apply <DATABASE_ID> --dir migrations
npx cf deploy
```

`cloudflare/cloudflare.config.ts` is the typed `cf` project config (`worker.env` holds the `DB` D1 and `BLOBS` R2 bindings, `entrypoint: "src/index.ts"`, `workersDev: true`). `wrangler` stays in `devDependencies` only because `cf` delegates bundling and the local dev server to it for plain Worker projects — all project commands and configuration go through `cf` (`npm run dev`, `npm run build`, `npm run deploy`, `npm run db:migrate:local`, `npm run db:migrate:remote`).

Local development without a Cloudflare account uses `cf dev` with local D1/R2 simulation (state lives in `cloudflare/.cloudflare/`):

```bash
cd cloudflare
npm run db:migrate:local
npm run dev          # cf dev → http://127.0.0.1:8787
node test-smoke.mjs
```

The placeholder database UUID in `cloudflare.config.ts` (`11111111-1111-4111-8111-111111111111`) is only for local development; `setup-cloudflare.sh` replaces it with your real D1 UUID before remote migrations/deploy. `npm run deploy:dry-run` builds and validates the Worker without uploading anything.

The Worker API is rooted at the deployment URL (`/workspaces`, `/workspaces/join`, `/me`, `/workspace/*`, `/servers/*`, `/blobs/<sha256>`), with `GET /health` for connectivity checks.

### Using it

1. **Create a workspace** on the first PC (**Cloud sync → Create a workspace**): Worker URL, workspace name, device name. You get an 8-character invite code.
2. **Join** on the friend's PC with the same Worker URL + invite code. Each PC gets its own device token; the admin can rotate the invite code or remove devices from the workspace card.
3. **Publish a local server** from the Cloud page (or the **Cloud sync** card on its Overview). The first upload sends the entire portable server; subsequent syncs upload only new/changed blobs plus a tiny manifest.
4. **Download** the server on the other PC. It is created as a new local server with a free local port and detected Java, linked permanently to that cloud server.
5. **Host:** press Start. Fable checks internet access and the cloud, acquires the **hosting lease**, pulls the newest revision (or pushes local changes when you're at head), starts the server, renews the lease every 60 s, auto-uploads while running every ~5 minutes, and on stop saves+uploads a new revision before releasing the lease. If the lease is lost or cannot be renewed for 3 minutes due to no internet, the server is stopped to prevent two PCs running diverged worlds.
6. **Singleplayer checkout:** on a stopped, synced server press **Check out world**. Fable takes a 12-hour editable lease, copies the main world folder (`level-name` from `server.properties`, default `world`) into the selected Minecraft saves folder (`~/.minecraft/saves`, Flatpak, Prism/ATLauncher/MultiMC/Modrinth profiles or a folder you browse to), and records the checkout in SQLite. Changes go in the copied save; the cloud stays locked to you. Later press **Upload world changes** to upload the world folder as a new cloud revision, copy it back into the server folder, and release the lock. **Cancel** releases the lock without uploading.
7. **Conflicts:** if this PC has unsynced local changes and the cloud has newer revisions, or the lease is lost mid-play, the link enters **Conflict** state and starting is blocked. Resolve from the Overview cloud card or Cloud page:
   - **Keep this PC's copy** uploads the local folder as the next cloud revision (previous revisions stay in cloud history).
   - **Use cloud copy** first creates a normal local safety backup in Backups, then replaces local tracked files with the cloud snapshot and removes extra local tracked files.
8. **Unlink from cloud** is a destructive action with a confirmation; it keeps the local files and stops syncing. The cloud copy remains in the workspace until deleted by the admin/creator from the Cloud page.

### Forced-sync rules

- Once a server is published or downloaded it has **no normal local-only mode**. Starting a linked server requires internet, the hosting lease, and being at cloud head after syncing.
- Only one device can hold a lock per cloud server: `host` (180 s TTL, renewed every 60 s while the server is active) or `edit` (12 h TTL, acquired for singleplayer checkout). Releasing or switching locks uses the owning device token only.
- A stop-time upload failure leaves the link in **Needs sync**, keeps retrying every 30 s while attempting to keep the lease alive, and never releases the lock until the new revision is committed (so the friend cannot pull a stale revision). A server restart in the meantime is handled by the start flow.
- Sync is full-folder-portable (mode `full`): worlds, mods, plugins, configs, scripts, `server.jar`, `libraries/`, `versions/` and root launch scripts are included so a downloaded server runs on the other PC without reinstalling loaders or mods. Excluded: `.fable/`, `logs/`, `crash-reports/`, `cache/`, `tmp/`, `backups/`, `backup/`, `.git/`, `session.lock`, `.DS_Store`, `Thumbs.db`, `*.zip.part` and temp downloads.
- Snapshot content is SHA-256 content-addressed; unchanged mods/libraries/world region files are never re-uploaded. Walking the folder uses an in-memory (size, mtime, hash) cache so repeated syncs only hash files that changed.
- Manifests also carry portable metadata: server name/loader/Minecraft version, loader version, memory, JVM args, launch kind/jar file, modpack reference, notes, EULA flag, the tracked content manifest and scheduled tasks. On download, local port and Java path/memory are chosen for that machine; on sync, content manifest and tasks are refreshed from the cloud without overwriting machine-local port/Java settings.
- Files are hashed and verified end-to-end (Worker verifies uploads; the client verifies downloads before writing). Single blobs are limited to 90 MB by the Worker request-body implementation.

### Known Cloud limitations

- **Singleplayer checkout copies only the main world folder.** Paper/Spigot-style servers split Nether/End into `world_nether`/`world_the_end`; those stay on the server and are not merged into the singleplayer save.
- **Modded singleplayer needs the same mods & loader on the client.** Fable syncs server mods/plugins and world files, but does not yet export a matching client modpack/instance for the singleplayer copy.
- **Player UUIDs** carry over best when both singleplayer and the server are online-mode with the same Microsoft account; offline-mode servers may have different player data.
- **Worker memory/size limits:** blobs > 90 MB are rejected; very large region files would need chunked upload support. Cloudflare free-tier D1/R2 limits apply to your account.
- **Device token storage:** tokens are stored in the local `fable.db` (`cloud_account` table), not yet in the OS keychain. Use the Worker over HTTPS and revoke lost devices from the workspace card.
- **Always-on hosting** is not provided: whichever PC holds the hosting lease must keep Fable open; if it crashes, the lease expires after 180 s.

## Data storage

The app data directory is resolved by Tauri (`app_data_dir`), typically:

- Linux: `~/.local/share/dev.fable.serversmc/`
- macOS: `~/Library/Application Support/dev.fable.serversmc/`
- Windows: `%APPDATA%\dev.fable.serversmc\`

Inside it:

```text
fable.db               # SQLite database: all Fable metadata (plus -wal/-shm while open)
servers/<server-id>/   # A normal Minecraft server folder, e.g.:
  server.properties    #   Game configuration (also editable with the guided editor)
  eula.txt
  world/  mods/  plugins/  config/  …
  whitelist.json       #   Game-managed JSON files Minecraft itself requires
  ops.json
  banned-players.json
  .fable/
    console.log        # Mirror of captured console output for the latest run
  backups/
    <id>.zip           # Standard backup archive (metadata lives in SQLite)
cloud/<cloud-server-id>/
  manifest-<rev>.json  # Cached cloud snapshot manifests for delta sync / conflict checks
```

### SQLite schema

`fable.db` uses SQLite in WAL mode with `PRAGMA foreign_keys = ON` and `PRAGMA user_version = 2` (existing databases are upgraded in place by `CREATE TABLE IF NOT EXISTS`):

| Table | Purpose |
| --- | --- |
| `servers` | Server configuration: loader/version, Java path, memory, port, JVM args, launch kind, optional modpack descriptor, auto-start/restart settings, notes and timestamps. |
| `content_entries` | Installed Modrinth content manifest per server (project/version IDs, title, icon, filename, relative path, install time). Primary key `(server_id, rel_path)`. |
| `tasks` | Scheduled automation tasks with schedule, next/last run, last result and display order. |
| `backups` | Backup records (name, archive filename, size, creation time, file count). |
| `backup_includes` | The top-level files/folders included in each backup. |
| `app_meta` | Small key/value metadata such as the schema version. |
| `cloud_account` | Singleton row for the connected Fable Cloud workspace: Worker URL, workspace name/id, invite code, device id/name, device token. |
| `cloud_links` | One row per cloud-linked server: cloud server id, base revision, sync state (`synced`, `uploading`, `downloading`, `needs_sync`, `conflict`, `checked_out`), last sync/error, and singleplayer checkout path/level/timestamp. |

`content_entries`, `tasks`, `backups`, `backup_includes` and `cloud_links` reference `servers(id)` with `ON DELETE CASCADE`, so deleting a server removes all of its metadata atomically. All queries use parameter binding.

### What remains JSON, and why

- **Minecraft's own files** — `whitelist.json`, `ops.json`, `banned-players.json`, `banned-ips.json`, `.mrpack` (`modrinth.index.json`) and Modrinth API payloads. These formats are defined by the game/ecosystem and must stay as they are to work with real servers and modpacks.
- **Game configuration** — `server.properties` stays a `.properties` file because Minecraft reads that file directly. Fable parses and writes it for the guided editor, while the property catalogue lives in the app.
- **Console logs** — `.fable/console.log` mirrors the latest captured output so logs survive an app restart; it is log data, not application metadata.

### Upgrading from the JSON-metadata version

On first start, `AppState::new` imports any legacy metadata it finds and renames the old files with a `.migrated` suffix so they are never imported twice:

- `.fable/server.json` → `servers` row
- `.fable/content.json` → `content_entries` rows
- `.fable/tasks.json` → `tasks` rows
- `backups/<id>.json` → `backups` + `backup_includes` rows

Settings → **Data & storage** shows the exact database path, engine badge and data folders, and can copy or open them.

## Security & safety notes

- All Fable metadata is read/written through parameterised SQLite statements; there is no JSON metadata file to corrupt or leave half-written.
- All client-supplied relative paths are validated component-by-component; `..`, absolute paths and `.fable` internal files are rejected where appropriate.
- Zip extraction and `.mrpack` overrides are path-checked; backslash separators are normalised.
- Downloads from PaperMC and Modrinth are checksum-verified; `.mrpack` files verify SHA-512 when present, otherwise SHA-1.
- Server IDs are restricted to ASCII letters, digits, `-` and `_`.
- External links are restricted to `http(s)` URLs.
- Forge/NeoForge launch scripts are executed with the selected Java's `bin` directory prepended to `PATH`, so the configured runtime is used instead of whichever `java` happens to be first on the system path.
- EULA acceptance is required before a server can be created. The EULA is never auto-accepted by the app without the user's checkbox.

## Good to know / current limitations

- **Scheduled tasks require Fable to be open.** There is no background daemon or system service yet.
- **Java is not bundled.** Fable detects and validates runtimes, but you install the JDK yourself.
- **No CurseForge integration** (it requires an API key and has different redistribution rules); Modrinth is used for content, modpacks and updates.
- **Server software is not auto-updated in place.** Create a new server (or replace the jar manually) to change Minecraft/loader versions; this avoids corrupting worlds or mismatched mods. Only the **desktop app itself** auto-updates (via GitHub Releases) and Modrinth content updates are checked/applied per item or in bulk.
- **Cloud sync requires deploying the Worker once** (`cloudflare/setup-cloudflare.sh` after `npx cf auth login`) and a Cloudflare account. It is designed for a small trusted friend group sharing an invite code, not for untrusted public multi-tenant use. See the known Cloud limitations above for singleplayer world-folder, blob-size and lease-expiry caveats.
- **Desktop releases are standalone executables only** (Linux x86_64 and Windows x86_64). There are no packaged installers, no desktop-menu/launcher integration, and no auto-update on other architectures. The executable must be in a writable folder for self-updating to work; it can't update itself from a read-only location.
- **Shaders are client-side** and are not managed by a server manager.
- **Port forwarding / firewall setup** remains the user's responsibility; Fable shows the local IP and port to share.
- **Forge 1.7.10-era installers, very old exotic loaders and modpack manifests other than Modrinth's** are not explicitly targeted.
- **Existing server import** supports Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge, NeoForge, Velocity, Waterfall and BungeeCord layouts. Exotic legacy launch setups (for example Forge servers with only a hand-written launch command and no `run.sh`/launch jar) may need a small launch script before they can be taken over. If logs and jar markers are missing, the Minecraft version may be shown as `unknown`; starting still works and you can pick the Java runtime manually. If your server uses a differently named startup script, Fable will not guess — select it manually in the existing-server step (`.sh`, `.bat`, `.cmd` or `.command`).
- **Launcher import** targets modern Prism Launcher and ATLauncher instances with Fabric, Quilt, Forge, NeoForge or vanilla. Legacy Fabric, LiteLoader, OptiFine-only instances and other launchers (MultiMC, Modrinth App, CurseForge App) are not auto-imported. Client worlds/saves are intentionally not imported; copy a world into the server's world folder yourself if you want to migrate a single-player world.
- **Launcher mod classification depends on Modrinth hashes.** Mods that are not published on Modrinth are classified only by filename heuristics and are otherwise kept as unverified — review the list before creating the server if a pack contains many CurseForge-exclusive mods.
- **Untested on Windows/macOS**: platform-specific code paths (`run.bat`, Windows Java scanning, macOS JVM folders) are implemented, but the primary development and runtime validation were on Linux.
- The browser preview mode is a demo (see above) and does not execute real servers.

## Possible next steps

- Server-software and loader in-place upgrade (with pre-upgrade backup).
- Per-server auto-backup retention policy and rotating snapshots.
- Cloud: chunked/resumable blob uploads for files over 90 MB, OS-keychain token storage, client modpack export for modded singleplayer checkout, Nether/End merge for Paper-style worlds, hosted Fable Cloud sign-in instead of invite codes, and cloud snapshot retention/cleanup.
- CurseForge / Hangar / Spigot resource providers behind user-supplied keys.
- World manager (seed, difficulty, gamerules, regenerate Nether/End, upload world zips).
- Tray icon controls and start-minimised option.
- Integration tests that execute real loader installs on CI runners with Java installed, and a two-client end-to-end sync test against a real Worker.

---

Built for people who just want their Minecraft server to work.
