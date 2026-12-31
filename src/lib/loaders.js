export const LOADERS = [
  {
    id: "vanilla",
    name: "Vanilla",
    group: "Vanilla",
    tagline: "Pure Minecraft",
    description: "The official Minecraft server jar from Mojang. No plugins or mods, perfectly stable.",
    accent: "#6ee7b7",
    letter: "V",
    mods: false,
    plugins: false,
    proxy: false,
  },
  {
    id: "paper",
    name: "Paper",
    group: "Plugins",
    tagline: "High-performance Spigot fork",
    description: "The most popular server software. Excellent performance, huge plugin ecosystem and configuration options.",
    accent: "#f6c453",
    letter: "P",
    mods: false,
    plugins: true,
    proxy: false,
  },
  {
    id: "purpur",
    name: "Purpur",
    group: "Plugins",
    tagline: "Paper with extra gameplay options",
    description: "A drop-in Paper fork with 100+ gameplay tweaks and configuration options. Supports Paper plugins.",
    accent: "#c084fc",
    letter: "P",
    mods: false,
    plugins: true,
    proxy: false,
  },
  {
    id: "folia",
    name: "Folia",
    group: "Plugins",
    tagline: "Region-threaded Paper fork",
    description: "Paper with regionised multithreading for very large player counts. Requires Folia-compatible plugins.",
    accent: "#f472b6",
    letter: "F",
    mods: false,
    plugins: true,
    proxy: false,
  },
  {
    id: "fabric",
    name: "Fabric",
    group: "Modded",
    tagline: "Lightweight, fast-updating mod loader",
    description: "Lightweight and fast mod loader with a massive library of mods for every version.",
    accent: "#e9c46a",
    letter: "F",
    mods: true,
    plugins: false,
    proxy: false,
  },
  {
    id: "quilt",
    name: "Quilt",
    group: "Modded",
    tagline: "Community-driven Fabric-compatible loader",
    description: "A fork of Fabric focused on modularity. Runs most Fabric mods alongside Quilt mods.",
    accent: "#b197fc",
    letter: "Q",
    mods: true,
    plugins: false,
    proxy: false,
  },
  {
    id: "forge",
    name: "Forge",
    group: "Modded",
    tagline: "The classic modding platform",
    description: "The long-standing mod loader with huge modpacks and deep mod compatibility across many versions.",
    accent: "#fb923c",
    letter: "F",
    mods: true,
    plugins: false,
    proxy: false,
  },
  {
    id: "neoforge",
    name: "NeoForge",
    group: "Modded",
    tagline: "Modern fork of Forge",
    description: "The successor to Forge for modern Minecraft versions with a growing ecosystem of mods and modpacks.",
    accent: "#f87171",
    letter: "N",
    mods: true,
    plugins: false,
    proxy: false,
  },
  {
    id: "velocity",
    name: "Velocity",
    group: "Proxies",
    tagline: "Modern, high-performance proxy",
    description: "A fast and flexible proxy for networks of Paper servers. Supports Velocity plugins.",
    accent: "#38bdf8",
    letter: "V",
    mods: false,
    plugins: true,
    proxy: true,
  },
  {
    id: "waterfall",
    name: "Waterfall",
    group: "Proxies",
    tagline: "BungeeCord fork with Paper improvements",
    description: "A drop-in BungeeCord replacement maintained by PaperMC, with better performance and stability.",
    accent: "#60a5fa",
    letter: "W",
    mods: false,
    plugins: true,
    proxy: true,
  },
  {
    id: "bungeecord",
    name: "BungeeCord",
    group: "Proxies",
    tagline: "Classic proxy for networks",
    description: "The original Minecraft proxy by SpigotMC. Great for linking multiple servers behind one address.",
    accent: "#93c5fd",
    letter: "B",
    mods: false,
    plugins: true,
    proxy: true,
  },
];

export const LOADERS_BY_ID = Object.fromEntries(LOADERS.map((l) => [l.id, l]));
export const LOADER_GROUPS = ["Vanilla", "Plugins", "Modded", "Proxies"];

export function loaderName(id) {
  return LOADERS_BY_ID[id]?.name || id || "Unknown";
}
export function loaderAccent(id) {
  return LOADERS_BY_ID[id]?.accent || "#45d87c";
}
export function isProxy(loader) {
  return !!LOADERS_BY_ID[loader]?.proxy;
}
export function supportsMods(loader) {
  return !!LOADERS_BY_ID[loader]?.mods;
}
export function supportsPlugins(loader) {
  return !!LOADERS_BY_ID[loader]?.plugins;
}

export const PROJECT_TYPES = {
  mod: { id: "mod", label: "Mods", singular: "Mod", folder: "mods", color: "#45d87c" },
  plugin: { id: "plugin", label: "Plugins", singular: "Plugin", folder: "plugins", color: "#f6c453" },
  modpack: { id: "modpack", label: "Modpacks", singular: "Modpack", folder: "", color: "#c084fc" },
  resourcepack: { id: "resourcepack", label: "Resource Packs", singular: "Resource pack", folder: "resourcepacks", color: "#38bdf8" },
  datapack: { id: "datapack", label: "Data Packs", singular: "Data pack", folder: "datapacks", color: "#fb923c" },
};

export function searchLoadersFor(loader, projectType) {
  if (projectType === "mod") {
    return { fabric: ["fabric"], quilt: ["quilt", "fabric"], forge: ["forge"], neoforge: ["neoforge"] }[loader] || [];
  }
  if (projectType === "plugin") {
    return (
      {
        paper: ["paper", "spigot", "bukkit"],
        purpur: ["purpur", "paper", "spigot", "bukkit"],
        folia: ["folia"],
        velocity: ["velocity"],
        waterfall: ["waterfall", "bungeecord"],
        bungeecord: ["bungeecord"],
      }[loader] || []
    );
  }
  return [];
}

export function searchLoaderFor(loader, projectType) {
  return searchLoadersFor(loader, projectType)[0] || null;
}

export function compatLoaders(loader, projectType) {
  if (projectType === "mod") {
    return { fabric: ["fabric"], quilt: ["quilt", "fabric"], forge: ["forge"], neoforge: ["neoforge"] }[loader] || [];
  }
  if (projectType === "plugin") {
    return (
      {
        paper: ["paper", "spigot", "bukkit"],
        purpur: ["purpur", "paper", "spigot", "bukkit"],
        folia: ["folia"],
        velocity: ["velocity"],
        waterfall: ["waterfall", "bungeecord"],
        bungeecord: ["bungeecord"],
      }[loader] || []
    );
  }
  return [];
}

export function versionCompatible(version, server, projectType) {
  if (!server || !version) return false;
  if (!(version.gameVersions || []).includes(server.mcVersion)) return false;
  const compat = compatLoaders(server.loader, projectType);
  if (!compat.length) return true;
  return (version.loaders || []).some((l) => compat.includes(l));
}

/** Describes what a server's imported pack came from (Modrinth, local .mrpack, Prism or ATLauncher). */
export function importSourceInfo(modpack) {
  const marker = modpack?.versionId || "";
  if (marker === "launcher:prism") {
    return { isLauncher: true, kind: "prism", label: "Prism Launcher", sourceLine: "Imported from Prism Launcher" };
  }
  if (marker === "launcher:atlauncher") {
    return { isLauncher: true, kind: "atlauncher", label: "ATLauncher", sourceLine: "Imported from ATLauncher" };
  }
  return { isLauncher: false, kind: "modpack", label: "Modpack", sourceLine: modpack?.versionNumber ? `Modpack ${modpack.versionNumber}` : "Modpack" };
}

export function contentCategoriesFor(loader) {
  const l = LOADERS_BY_ID[loader];
  if (!l) return [];
  if (l.proxy) return ["plugin"];
  const out = [];
  if (l.mods) out.push("mod");
  if (l.plugins) out.push("plugin");
  out.push("datapack", "resourcepack");
  return out;
}

export const JAVA_FLAG_PRESETS = [
  {
    id: "aikar",
    name: "Aikar's flags (G1GC)",
    description: "Well-tested GC tuning for Minecraft servers. Great default for most Paper/Fabric servers.",
    flags:
      "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:+AlwaysPreTouch -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M -XX:G1ReservePercent=20 -XX:G1HeapWastePercent=5 -XX:G1MixedGCCountTarget=4 -XX:InitiatingHeapOccupancyPercent=15 -XX:G1MixedGCLiveThresholdPercent=90 -XX:G1RSetUpdatingPauseTimePercent=5 -XX:SurvivorRatio=32 -XX:+PerfDisableSharedMem -XX:MaxTenuringThreshold=1 -Dusing.aikars.flags=https://mcflags.emc.gs -Daikars.new.flags=true",
  },
  {
    id: "zgc",
    name: "Generational ZGC (Java 21+)",
    description: "Ultra-low pause garbage collector for large heaps. Uses more CPU and memory.",
    flags: "-XX:+UseZGC -XX:+ZGenerational -XX:+AlwaysPreTouch",
  },
  {
    id: "proxy",
    name: "Low-overhead proxy flags",
    description: "Lightweight GC settings tuned for Velocity/Waterfall proxies.",
    flags: "-XX:+UseG1GC -XX:G1HeapRegionSize=4M -XX:+UnlockExperimentalVMOptions -XX:+ParallelRefProcEnabled -XX:+AlwaysPreTouch -XX:MaxInlineLevel=15",
  },
];
