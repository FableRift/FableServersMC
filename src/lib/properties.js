export const PROPERTY_CATEGORIES = [
  { id: "network", label: "Network", description: "Ports, connections and server list behaviour" },
  { id: "gameplay", label: "Gameplay", description: "Rules and mechanics for players" },
  { id: "world", label: "World", description: "World generation and level settings" },
  { id: "players", label: "Players & Security", description: "Access control, permissions and identity" },
  { id: "performance", label: "Performance", description: "Chunk loading, ticking and memory behaviour" },
  { id: "chat", label: "Chat & Resource Packs", description: "Messages, MOTD and server resource pack" },
  { id: "rcon", label: "RCON & Query", description: "Remote console and server query protocols" },
  { id: "advanced", label: "Advanced", description: "Diagnostics and niche options" },
  { id: "other", label: "Other / Custom", description: "Extra options found in your server.properties" },
];

const p = (key, label, category, type, def, description, extra = {}) => ({
  key,
  label,
  category,
  type,
  default: def,
  description,
  ...extra,
});

export const PROPERTY_CATALOG = [
  // Network
  p("server-port", "Server port", "network", "number", "25565", "The TCP port the server listens on. Players connect to this port; changing it requires a restart and a matching router/firewall rule.", { min: 1, max: 65535 }),
  p("server-ip", "Bind address", "network", "text", "", "IP address to bind to. Leave blank to listen on all interfaces."),
  p("max-players", "Max players", "network", "number", "20", "Maximum number of players allowed online at the same time.", { min: 1, max: 10000 }),
  p("online-mode", "Online mode", "network", "bool", "true", "Verify players with Mojang authentication. Disable only for proxy networks or private offline servers."),
  p("prevent-proxy-connections", "Prevent proxy connections", "network", "bool", "false", "Reject players whose IP does not match their Mojang session (blocks VPN/proxy joins)."),
  p("network-compression-threshold", "Compression threshold", "network", "number", "256", "Packets larger than this many bytes are compressed. -1 disables compression; 256 is a good default.", { min: -1, max: 65535 }),
  p("rate-limit", "Packet rate limit", "network", "number", "0", "Maximum packets per second per player before being kicked. 0 disables the limit.", { min: 0, max: 10000 }),
  p("accepts-transfers", "Accept transfers", "network", "bool", "false", "Allow players to be transferred to this server from another server (1.20.5+)."),
  p("enable-status", "Enable server status", "network", "bool", "true", "Respond to server list pings. Disable to hide the server from the multiplayer list."),
  p("hide-online-players", "Hide online players", "network", "bool", "false", "Do not send the player list to server list pings."),
  p("pause-when-empty-seconds", "Pause when empty (seconds)", "network", "number", "60", "Pause the server when no players are online for this many seconds. 0 disables pausing.", { min: 0, max: 86400 }),
  p("player-idle-timeout", "Idle kick timeout", "players", "number", "0", "Kick players that are idle for this many minutes. 0 disables idle kicks.", { min: 0, max: 10080 }),

  // Gameplay
  p("difficulty", "Difficulty", "gameplay", "select", "easy", "Sets the game difficulty, affecting mob damage, hunger and more.", { options: [["peaceful", "Peaceful"], ["easy", "Easy"], ["normal", "Normal"], ["hard", "Hard"]] }),
  p("gamemode", "Default game mode", "gameplay", "select", "survival", "Game mode for players joining for the first time.", { options: [["survival", "Survival"], ["creative", "Creative"], ["adventure", "Adventure"], ["spectator", "Spectator"]] }),
  p("force-gamemode", "Force game mode", "gameplay", "bool", "false", "Reset every player's game mode to the default when they join."),
  p("hardcore", "Hardcore", "gameplay", "bool", "false", "Players are put into spectator mode when they die. World difficulty is locked to Hard."),
  p("pvp", "PvP", "gameplay", "bool", "true", "Allow players to damage each other."),
  p("allow-flight", "Allow flight", "gameplay", "bool", "false", "Allow players to fly in Survival. Prevents kicks for flying; enable for creative plugins or flying mods."),
  p("spawn-monsters", "Spawn monsters", "gameplay", "bool", "true", "Spawn hostile mobs."),
  p("spawn-animals", "Spawn animals", "gameplay", "bool", "true", "Spawn passive animals."),
  p("spawn-npcs", "Spawn villagers", "gameplay", "bool", "true", "Spawn NPCs such as villagers."),
  p("generate-structures", "Generate structures", "gameplay", "bool", "true", "Generate structures such as villages and temples in new chunks."),
  p("enable-command-block", "Command blocks", "gameplay", "bool", "false", "Enable command blocks in the world."),
  p("max-world-size", "Max world radius", "gameplay", "number", "29999984", "Maximum world border radius in blocks (1–29999984).", { min: 1, max: 29999984 }),
  p("spawn-protection", "Spawn protection radius", "players", "number", "16", "Radius around spawn where non-op players cannot build or break blocks. 0 disables it.", { min: 0, max: 29999984 }),

  // World
  p("level-name", "World folder name", "world", "text", "world", "Folder name for the main world. Changing this loads a different world; dimensional worlds use the suffix _nether and _the_end."),
  p("level-seed", "World seed", "world", "text", "", "Seed used when generating a new world. Leave blank for a random seed."),
  p("level-type", "World type", "world", "text", "minecraft:normal", "World generator preset, e.g. minecraft:normal, minecraft:flat, minecraft:large_biomes, minecraft:amplified. Modded servers may have custom types."),
  p("allow-nether", "Allow Nether", "world", "bool", "true", "Allow players to travel to the Nether dimension."),
  p("initial-enabled-packs", "Initial enabled data packs", "world", "text", "vanilla", "Comma-separated list of data packs enabled for new worlds, or 'vanilla'."),
  p("initial-disabled-packs", "Initial disabled data packs", "world", "text", "", "Comma-separated list of data packs present but disabled for new worlds."),

  // Players & Security
  p("white-list", "Whitelist", "players", "bool", "false", "Only allow players on the whitelist to join."),
  p("enforce-whitelist", "Enforce whitelist on reload", "players", "bool", "false", "Immediately kick players who are removed from the whitelist when it is reloaded."),
  p("enforce-secure-profile", "Require secure chat signatures", "players", "bool", "true", "Require players to have a Mojang-signed public key to chat (1.19.1+)."),
  p("op-permission-level", "Operator permission level", "players", "select", "4", "Default permission level for new operators (1–4). 4 grants full control.", { options: [["1", "Level 1 — bypass spawn protection"], ["2", "Level 2 — command blocks & /clear"], ["3", "Level 3 — manage players"], ["4", "Level 4 — full control"]] }),
  p("function-permission-level", "Function permission level", "players", "select", "2", "Default permission level for functions in data packs (1–4).", { options: [["1", "Level 1"], ["2", "Level 2"], ["3", "Level 3"], ["4", "Level 4"]] }),
  p("log-ips", "Log player IPs", "players", "bool", "true", "Write player IP addresses to the server log when they join."),

  // Performance
  p("view-distance", "View distance", "performance", "number", "10", "Server-side view distance in chunks (3–32). Higher values use much more CPU and bandwidth.", { min: 3, max: 32 }),
  p("simulation-distance", "Simulation distance", "performance", "number", "10", "Distance in chunks where entities and block ticks are simulated (3–32).", { min: 3, max: 32 }),
  p("entity-broadcast-range-percentage", "Entity broadcast range %", "performance", "number", "100", "Scale factor for how far entities are sent to players. Lower values reduce bandwidth.", { min: 10, max: 1000 }),
  p("sync-chunk-writes", "Synchronous chunk writes", "performance", "bool", "true", "Write chunk data to disk synchronously. Disabling can improve performance at a small risk of world corruption on crashes."),
  p("max-tick-time", "Max tick time (ms)", "performance", "number", "60000", "Watchdog timeout per tick in milliseconds. -1 disables the watchdog.", { min: -1, max: 3600000 }),
  p("max-chained-neighbor-updates", "Max chained neighbor updates", "performance", "number", "1000000", "Limit for chained block/neighbor updates to prevent runaway redstone or modded contraptions.", { min: 0, max: 10000000 }),
  p("use-native-transport", "Use native transport", "performance", "bool", "true", "Use Linux native networking (epoll) for better performance when available."),
  p("region-file-compression", "Region file compression", "performance", "select", "deflate", "Compression algorithm for region files. LZ4 is faster; deflate is the safest default.", { options: [["deflate", "Deflate (default)"], ["lz4", "LZ4 (faster, more disk)"], ["none", "None (fastest, largest)"]] }),

  // Chat & Resource Packs
  p("motd", "Message of the day", "chat", "text", "A Minecraft Server", "Text shown under the server name in the multiplayer list."),
  p("broadcast-console-to-ops", "Broadcast console commands to ops", "chat", "bool", "true", "Send command output from the console to online operators."),
  p("require-resource-pack", "Require resource pack", "chat", "bool", "false", "Kick players who decline the server resource pack."),
  p("resource-pack", "Resource pack URL", "chat", "text", "", "Direct download URL of a server resource pack."),
  p("resource-pack-prompt", "Resource pack prompt", "chat", "text", "", "Custom prompt shown when asking players to download the resource pack."),
  p("resource-pack-sha1", "Resource pack SHA-1", "chat", "text", "", "SHA-1 hash of the resource pack file. Recommended when using a resource pack."),
  p("resource-pack-id", "Resource pack ID", "chat", "text", "", "Optional UUID identifying the resource pack (1.20.3+)."),
  p("text-filtering-config", "Text filtering config", "chat", "text", "", "Path to a JSON text filtering configuration. Leave blank to disable."),
  p("bug-report-link", "Bug report link", "chat", "text", "", "Custom URL shown to players when they report a bug (1.20.1+)."),

  // RCON & Query
  p("enable-rcon", "Enable RCON", "rcon", "bool", "false", "Enable remote console access. Never expose the RCON port to the internet."),
  p("rcon.port", "RCON port", "rcon", "number", "25575", "TCP port for RCON connections.", { min: 1, max: 65535 }),
  p("rcon.password", "RCON password", "rcon", "password", "", "Password for RCON. Set a strong password before enabling RCON."),
  p("broadcast-rcon-to-ops", "Broadcast RCON to ops", "rcon", "bool", "true", "Show RCON command output to online operators."),
  p("enable-query", "Enable GameSpy query", "rcon", "bool", "false", "Enable the GameSpy4 query protocol for server list tools."),
  p("query.port", "Query port", "rcon", "number", "25565", "UDP port used for query responses.", { min: 1, max: 65535 }),

  // Advanced
  p("enable-jmx-monitoring", "Enable JMX monitoring", "advanced", "bool", "false", "Expose MBean metrics over JMX for external monitoring tools."),
  p("snooper-enabled", "Snooper", "advanced", "bool", "false", "Allow sending anonymous usage statistics to Mojang. Disabled by default."),
];

export const PROPERTY_BY_KEY = Object.fromEntries(PROPERTY_CATALOG.map((d) => [d.key, d]));
