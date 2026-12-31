<script>
  import { onDestroy } from "svelte";
  import Modal from "./Modal.svelte";
  import LoaderBadge from "./LoaderBadge.svelte";
  import {
    ArrowLeft, ArrowRight, Check, Search, Download, Loader2, AlertTriangle, RefreshCw,
    FolderOpen, Package, ChevronDown, CheckCircle2, Info, XCircle, Server, Rocket, ExternalLink,
    Cpu, Globe, FileArchive, Sparkles, Laptop, ListChecks, RotateCcw, X, ShieldCheck,
  } from "lucide-svelte";
  import { api, onEvent, pickFiles, pickDirectory, openExternal } from "../api.js";
  import { wizard, closeWizard, meta, toast, upsertServer, refreshRuntimes, navigate, formatNumber, formatBytes } from "../stores.js";
  import { LOADERS, LOADERS_BY_ID, JAVA_FLAG_PRESETS, searchLoaderFor, loaderName, isProxy } from "../loaders.js";

  let lastWizardRef = null;

  // Flow state
  let mode = "software"; // software | modpack | import | launcher
  let stepId = "software";
  let creating = false;
  let createdServer = null;
  let error = null;
  let progress = { percent: 0, stage: "", message: "", indeterminate: false };
  let progressServerId = null;
  let unlistenProgress = null;
  let generation = 0;

  // Software state
  let selectedLoader = "paper";
  let gameVersions = [];
  let gameVersionsError = "";
  let loadingGameVersions = false;
  let mcVersion = "";
  let builds = [];
  let buildingError = "";
  let loadingBuilds = false;
  let loaderBuild = "";
  let versionSearch = "";
  let showSnapshots = false;

  // Modpack state
  let packQuery = "";
  let packHits = [];
  let packTotal = 0;
  let packSearching = false;
  let packSearchError = "";
  let packSearchTimer = null;
  let packOffset = 0;
  let selectedPack = null;
  let packVersions = [];
  let packVersionsLoading = false;
  let packVersionsError = "";
  let selectedPackVersion = null;

  // Import state
  let importPath = "";
  let importInfo = null;
  let importBusy = false;
  let importError = "";

  // Launcher instance import state (Prism Launcher / ATLauncher)
  let launcherInstances = [];
  let launcherSearchedPaths = [];
  let launcherScanning = false;
  let launcherScanError = "";
  let launcherScanLoaded = false;
  let launcherQuery = "";
  let selectedLauncherInstance = null;
  let launcherAnalysis = null;
  let launcherAnalysisLoading = false;
  let launcherAnalysisError = "";
  let launcherScanProgress = { percent: 0, message: "", stage: "" };
  let launcherIncluded = {};
  let launcherFilter = "all"; // all | kept | removed
  let launcherReviewQuery = "";
  let launcherAnalysisCache = {};
  let unlistenScan = null;
  let launcherScanSeq = 0;
  let launcherAnalysisSeq = 0;

  // Existing server folder import state
  let existingPath = "";
  let existingInfo = null;
  let existingBusy = false;
  let existingError = "";
  let existingScriptOverride = null;
  let importMode = "move";

  // Configure state
  let name = "My Minecraft Server";
  let port = 25565;
  let memMax = 2048;
  let memMin = 2048;
  let javaPath = "java";
  let javaCustom = false;
  let customJavaPath = "";
  let customJavaInfo = null;
  let customJavaError = "";
  let javaTesting = false;
  let javaTouched = false;
  let jvmArgs = "";
  let eula = false;
  let showAdvanced = false;

  $: steps = mode === "software"
    ? [{ id: "software", label: "Software" }, { id: "version", label: "Version" }, { id: "configure", label: "Configure" }, { id: "install", label: "Install" }]
    : mode === "modpack"
    ? [{ id: "modpack", label: "Modpack" }, { id: "packVersion", label: "Version" }, { id: "configure", label: "Configure" }, { id: "install", label: "Install" }]
    : mode === "import"
    ? [{ id: "import", label: "Modpack file" }, { id: "configure", label: "Configure" }, { id: "install", label: "Install" }]
    : mode === "launcher"
    ? [{ id: "launcher", label: "Launcher" }, { id: "modReview", label: "Review mods" }, { id: "configure", label: "Configure" }, { id: "install", label: "Install" }]
    : [{ id: "existing", label: "Server folder" }, { id: "configure", label: "Configure" }, { id: "install", label: "Import" }];
  $: stepIndex = Math.max(0, steps.findIndex((s) => s.id === stepId));

  // Derived selected game version / recommended Java
  $: selectedGameVersion = gameVersions.find((v) => v.id === mcVersion) || null;
  $: packLoader = selectedPackVersion ? (selectedPackVersion.loaders || []).find((l) => ["fabric", "quilt", "forge", "neoforge"].includes(l)) || "" : "";
  $: packMc = selectedPackVersion?.gameVersions?.[0] || "";
  $: launcherSummary = selectedLauncherInstance;
  $: effectiveLoader = mode === "software" ? selectedLoader
    : mode === "modpack" ? packLoader
    : mode === "import" ? importInfo?.loader || ""
    : mode === "launcher" ? launcherSummary?.loader || ""
    : existingInfo?.loader || "";
  $: effectiveMc = mode === "software" ? mcVersion
    : mode === "modpack" ? packMc
    : mode === "import" ? importInfo?.mcVersion || ""
    : mode === "launcher" ? launcherSummary?.mcVersion || ""
    : existingInfo?.mcVersion || "";
  $: effectiveLoaderVersion = mode === "software" ? loaderBuild
    : mode === "modpack" ? ""
    : mode === "import" ? importInfo?.loaderVersion || ""
    : mode === "launcher" ? launcherSummary?.loaderVersion || ""
    : existingInfo?.loaderVersion || "";
  $: requiredJava = mode === "software" ? selectedGameVersion?.javaMin ?? recommendedJava(mcVersion)
    : mode === "import" ? recommendedJava(importInfo?.mcVersion)
    : mode === "launcher" ? recommendedJava(launcherSummary?.mcVersion)
    : mode === "existing" ? recommendedJava(existingInfo?.mcVersion)
    : recommendedJava(packMc);
  $: javas = $meta?.java || [];
  $: chosenJava = javaCustom ? customJavaInfo : javas.find((j) => j.path === javaPath) || null;
  $: effectiveJavaPath = javaCustom ? customJavaPath.trim() : javaPath;
  $: javaTooOld = requiredJava != null && chosenJava != null && chosenJava.major < requiredJava;

  $: totalMem = $meta?.totalMemoryMb || 0;
  $: maxAlloc = Math.max(1024, Math.floor(((totalMem || 16384) - 512) / 256) * 256);
  $: memMaxGb = (memMax / 1024).toFixed(1);

  $: visibleGameVersions = gameVersions.filter((v) => {
    if (!showSnapshots && v.kind !== "release") return false;
    const q = versionSearch.trim().toLowerCase();
    if (q && !v.id.toLowerCase().includes(q)) return false;
    return true;
  });
  $: nameValid = name.trim().length > 0 && name.trim().length <= 60;
  $: portValid = Number.isInteger(Number(port)) && Number(port) >= 1 && Number(port) <= 65535;
  $: memValid = Number(memMax) >= 256 && Number(memMin) >= 0 && Number(memMin) <= Number(memMax);
  $: configValid = nameValid && portValid && memValid && !!effectiveJavaPath && eula && !!effectiveLoader && !!effectiveMc && !javaTooOld;

  $: canNext = (() => {
    if (creating || createdServer) return false;
    switch (stepId) {
      case "software": return !!selectedLoader;
      case "version": return !!mcVersion && !!loaderBuild;
      case "modpack": return !!selectedPack;
      case "packVersion": return !!selectedPackVersion && !!packLoader && !!packMc;
      case "import": return !!importInfo && !!importInfo.loader && !!importInfo.mcVersion;
      case "launcher": return !!selectedLauncherInstance;
      case "modReview": return !!launcherAnalysis && !launcherAnalysisLoading;
      case "existing": return !!existingInfo && existingInfo.supported && !existingBusy;
      case "configure": return configValid;
      default: return false;
    }
  })();

  function recommendedJava(mc) {
    if (!mc) return null;
    if (String(mc).startsWith("26.")) return 25;
    const n = String(mc).split(/[^0-9]+/).filter(Boolean).map(Number);
    if (n.length < 2 || n[0] !== 1) return null;
    const minor = n[1];
    const patch = n[2] || 0;
    if (minor >= 21) return 21;
    if (minor === 20 && patch >= 5) return 21;
    if (minor >= 18) return 17;
    if (minor === 17) return 16;
    return 8;
  }

  function javaLabel(j) {
    return `Java ${j.major} · ${j.vendor} (${j.version})`;
  }

  function pickJavaForRequirement(req, force = false) {
    if (javaTouched && !force) return;
    const list = javas;
    if (!list.length) return;
    let chosen = null;
    if (req != null) {
      const suitable = list.filter((j) => j.major >= req).sort((a, b) => a.major - b.major);
      chosen = suitable[0] || null;
    }
    if (!chosen) {
      // Prefer a common LTS-ish Java if it satisfies the requirement; otherwise newest.
      chosen = list[0];
    }
    javaCustom = false;
    javaPath = chosen.path;
  }

  function resetFlowState() {
    generation++;
    if (packSearchTimer) clearTimeout(packSearchTimer);
    mode = "software";
    stepId = "software";
    creating = false;
    createdServer = null;
    error = null;
    progress = { percent: 0, stage: "", message: "", indeterminate: false };
    progressServerId = null;
    selectedLoader = "paper";
    gameVersions = [];
    gameVersionsError = "";
    loadingGameVersions = false;
    mcVersion = "";
    builds = [];
    buildingError = "";
    loadingBuilds = false;
    loaderBuild = "";
    versionSearch = "";
    showSnapshots = false;
    packQuery = "";
    packHits = [];
    packTotal = 0;
    packSearching = false;
    packSearchError = "";
    packOffset = 0;
    selectedPack = null;
    packVersions = [];
    packVersionsLoading = false;
    packVersionsError = "";
    selectedPackVersion = null;
    importPath = "";
    importInfo = null;
    importBusy = false;
    importError = "";
    launcherInstances = [];
    launcherSearchedPaths = [];
    launcherScanning = false;
    launcherScanError = "";
    launcherScanLoaded = false;
    launcherQuery = "";
    selectedLauncherInstance = null;
    launcherAnalysis = null;
    launcherAnalysisLoading = false;
    launcherAnalysisError = "";
    launcherScanProgress = { percent: 0, message: "", stage: "" };
    launcherIncluded = {};
    launcherFilter = "all";
    launcherReviewQuery = "";
    launcherAnalysisCache = {};
    launcherScanSeq++;
    launcherAnalysisSeq++;
    existingPath = "";
    existingInfo = null;
    existingBusy = false;
    existingError = "";
    existingScriptOverride = null;
    importMode = "move";
    name = "My Minecraft Server";
    eula = false;
    jvmArgs = "";
    showAdvanced = false;
    javaTouched = false;
    javaCustom = false;
    customJavaPath = "";
    customJavaInfo = null;
    customJavaError = "";
    port = 25565;
    const alloc = totalMem > 2048 ? Math.min(4096, Math.max(1024, Math.floor((totalMem - 1024) / 512) * 512)) : 2048;
    memMax = alloc;
    memMin = alloc;
    if (javas.length) {
      javaPath = javas[0].path;
    } else {
      javaCustom = true;
      javaPath = "__custom__";
    }
  }

  $: if ($wizard.open && $wizard !== lastWizardRef) {
    lastWizardRef = $wizard;
    handleOpen($wizard.prefill);
  }
  $: if (!$wizard.open && lastWizardRef) {
    lastWizardRef = null;
    stopListening();
  }

  async function handleOpen(prefill) {
    resetFlowState();
    stopListening();
    api.suggestPort().then((p) => {
      if (p && port === 25565) port = p;
    }).catch(() => {});
    if (prefill?.mode === "modpack") {
      mode = "modpack";
      stepId = "packVersion";
      selectedPack = {
        projectId: prefill.projectId,
        title: prefill.title || "Modpack",
        iconUrl: prefill.iconUrl || null,
        description: prefill.description || "",
        author: prefill.author || "",
      };
      await loadPackVersions();
      if (prefill.versionId) {
        const found = packVersions.find((v) => v.id === prefill.versionId);
        if (found) {
          choosePackVersion(found, true);
          pickJavaForRequirement(recommendedJava(found.gameVersions?.[0]), true);
        }
        stepId = "configure";
      }
    } else if (prefill?.mode === "import") {
      mode = "import";
      stepId = "import";
      if (prefill.path) {
        importPath = prefill.path;
        await inspectImport();
      }
    } else if (prefill?.mode === "launcher") {
      mode = "launcher";
      stepId = "launcher";
      await loadLauncherInstances();
    } else if (prefill?.mode === "existing") {
      mode = "existing";
      stepId = "existing";
      if (prefill.path) {
        existingPath = prefill.path;
        await inspectExistingFolder();
      }
    } else {
      mode = "software";
      stepId = "software";
      await loadGameVersions(selectedLoader);
    }
  }

  function stopListening() {
    if (unlistenProgress) {
      try { unlistenProgress(); } catch {}
      unlistenProgress = null;
    }
    if (unlistenScan) {
      try { unlistenScan(); } catch {}
      unlistenScan = null;
    }
  }

  function stopScanListener() {
    if (unlistenScan) {
      try { unlistenScan(); } catch {}
      unlistenScan = null;
    }
  }

  function requestClose() {
    if (creating && !error && !createdServer) return;
    if (createdServer) {
      toast(`${createdServer.name} is ready in your server list.`, "success", "Server created");
    }
    closeWizard();
  }

  function switchMode(next) {
    if (creating) return;
    if (mode === next) return;
    mode = next;
    createdServer = null;
    error = null;
    if (next === "software") {
      stepId = "software";
      if (!gameVersions.length) loadGameVersions(selectedLoader);
    } else if (next === "modpack") {
      stepId = "modpack";
      selectedPack = null;
      selectedPackVersion = null;
      if (packHits.length === 0) searchPacks(true);
    } else if (next === "launcher") {
      stepId = "launcher";
      selectedLauncherInstance = null;
      launcherAnalysis = null;
      launcherAnalysisError = "";
      if (!launcherScanLoaded && !launcherScanning) loadLauncherInstances();
    } else if (next === "existing") {
      stepId = "existing";
      existingInfo = null;
      existingError = "";
    } else {
      stepId = "import";
    }
  }

  // ---------------- Software / versions ----------------

  async function chooseLoader(id) {
    if (selectedLoader === id && gameVersions.length) return;
    selectedLoader = id;
    mcVersion = "";
    loaderBuild = "";
    builds = [];
    await loadGameVersions(id);
  }

  async function loadGameVersions(loader) {
    loadingGameVersions = true;
    gameVersionsError = "";
    gameVersions = [];
    mcVersion = "";
    builds = [];
    loaderBuild = "";
    try {
      const list = await api.getGameVersions(loader);
      if (selectedLoader !== loader) return;
      gameVersions = list;
      const first = list.find((v) => v.kind === "release") || list[0];
      if (first) {
        mcVersion = first.id;
        await loadBuilds(first.id);
        pickJavaForRequirement(first.javaMin ?? recommendedJava(first.id));
      }
    } catch (e) {
      gameVersionsError = String(e?.message || e);
    } finally {
      loadingGameVersions = false;
    }
  }

  async function loadBuilds(mc) {
    if (!mc) return;
    loadingBuilds = true;
    buildingError = "";
    builds = [];
    loaderBuild = "";
    try {
      const list = await api.getLoaderBuilds(selectedLoader, mc);
      if (mcVersion !== mc) return;
      builds = list;
      const firstStable = list.find((b) => b.stable) || list[0];
      loaderBuild = firstStable ? firstStable.id : "";
    } catch (e) {
      buildingError = String(e?.message || e);
    } finally {
      loadingBuilds = false;
    }
  }

  function selectMc(id) {
    if (mcVersion === id) return;
    mcVersion = id;
    versionSearch = "";
    const v = gameVersions.find((x) => x.id === id);
    pickJavaForRequirement(v?.javaMin ?? recommendedJava(id));
    loadBuilds(id);
  }

  // ---------------- Modpacks ----------------

  function onPackQueryInput() {
    if (packSearchTimer) clearTimeout(packSearchTimer);
    packSearchTimer = setTimeout(() => searchPacks(true), 350);
  }

  async function searchPacks(reset = true) {
    if (reset) packOffset = 0;
    packSearching = true;
    packSearchError = "";
    try {
      const res = await api.modrinthSearch({
        query: packQuery.trim(),
        projectType: "modpack",
        sort: packQuery.trim() ? "relevance" : "downloads",
        offset: reset ? 0 : packOffset,
        limit: 12,
        serverOnly: true,
      });
      if (reset) {
        packHits = res.hits;
      } else {
        packHits = [...packHits, ...res.hits];
      }
      packTotal = res.totalHits;
      packOffset = packHits.length;
    } catch (e) {
      packSearchError = String(e?.message || e);
    } finally {
      packSearching = false;
    }
  }

  function pickPack(hit) {
    selectedPack = {
      projectId: hit.projectId,
      title: hit.title,
      iconUrl: hit.iconUrl,
      description: hit.description,
      author: hit.author,
      downloads: hit.downloads,
      categories: hit.categories,
    };
    selectedPackVersion = null;
    packVersions = [];
    stepId = "packVersion";
    loadPackVersions();
  }

  async function loadPackVersions() {
    packVersionsLoading = true;
    packVersionsError = "";
    packVersions = [];
    try {
      const list = await api.modrinthVersions(selectedPack.projectId, null, null);
      packVersions = list;
      const first = list.find((v) => v.versionType === "release") || list[0];
      if (first) choosePackVersion(first);
    } catch (e) {
      packVersionsError = String(e?.message || e);
    } finally {
      packVersionsLoading = false;
    }
  }

  function choosePackVersion(v, forceJava = false) {
    selectedPackVersion = v;
    pickJavaForRequirement(recommendedJava(v?.gameVersions?.[0]), forceJava);
  }

  function loaderSupportedByVersion(v) {
    return (v?.loaders || []).some((l) => ["fabric", "quilt", "forge", "neoforge"].includes(l));
  }

  // ---------------- Import ----------------

  async function pickImportFile() {
    importError = "";
    try {
      const picked = await pickFiles({ title: "Choose a Modrinth modpack", filters: [{ name: "Modrinth modpack", extensions: ["mrpack"] }] });
      if (!picked) return;
      importPath = Array.isArray(picked) ? picked[0] : picked;
      await inspectImport();
    } catch (e) {
      importError = String(e?.message || e);
    }
  }

  async function inspectImport() {
    if (!importPath) return;
    importBusy = true;
    importError = "";
    importInfo = null;
    try {
      const info = await api.inspectMrpack(importPath);
      importInfo = info;
      if (!info.loader) {
        importError = "This modpack does not declare a supported mod loader (Fabric, Quilt, Forge or NeoForge).";
      }
      pickJavaForRequirement(recommendedJava(info.mcVersion), true);
      if (info.name && name === "My Minecraft Server") name = info.name.slice(0, 60);
    } catch (e) {
      importError = String(e?.message || e);
    } finally {
      importBusy = false;
    }
  }

  // ---------------- Launcher instances (Prism Launcher / ATLauncher) ----------------

  $: filteredLauncherInstances = (() => {
    const q = launcherQuery.trim().toLowerCase();
    if (!q) return launcherInstances;
    return launcherInstances.filter((inst) =>
      `${inst.name} ${inst.launcherName} ${inst.loader} ${inst.mcVersion} ${inst.path} ${inst.packName || ""}`.toLowerCase().includes(q)
    );
  })();
  $: launcherIncludedCount = launcherAnalysis ? launcherAnalysis.mods.filter((m) => launcherIncluded[m.fileName]).length : 0;
  $: launcherTotalCount = launcherAnalysis ? launcherAnalysis.mods.length : 0;
  $: launcherRemovedNow = launcherTotalCount - launcherIncludedCount;
  $: launcherManualIncluded = launcherAnalysis ? launcherAnalysis.mods.filter((m) => m.remove && launcherIncluded[m.fileName]).length : 0;
  $: launcherManualExcluded = launcherAnalysis ? launcherAnalysis.mods.filter((m) => !m.remove && !launcherIncluded[m.fileName]).length : 0;
  $: launcherReviewMods = (() => {
    if (!launcherAnalysis) return [];
    const q = launcherReviewQuery.trim().toLowerCase();
    let list = launcherAnalysis.mods.filter((m) => {
      if (launcherFilter === "kept") return !!launcherIncluded[m.fileName];
      if (launcherFilter === "removed") return !launcherIncluded[m.fileName];
      return true;
    });
    if (q) {
      list = list.filter((m) => `${m.title} ${m.fileName} ${m.reason} ${m.version || ""}`.toLowerCase().includes(q));
    }
    return [...list].sort((a, b) => {
      const ia = launcherIncluded[a.fileName] ? 0 : 1;
      const ib = launcherIncluded[b.fileName] ? 0 : 1;
      return ia - ib || a.title.toLowerCase().localeCompare(b.title.toLowerCase());
    });
  })();

  async function loadLauncherInstances(customPath = null) {
    const seq = ++launcherScanSeq;
    launcherScanning = true;
    launcherScanError = "";
    try {
      let list = [];
      if (customPath) {
        list = await api.scanLauncherFolder(customPath);
        if (seq !== launcherScanSeq) return;
        launcherSearchedPaths = [customPath];
        toast(`Found ${list.length} launcher instance${list.length === 1 ? "" : "s"} in that folder.`, "success");
      } else {
        const res = await api.scanLauncherInstances();
        if (seq !== launcherScanSeq) return;
        list = res.instances || [];
        launcherSearchedPaths = res.searchedPaths || [];
      }
      launcherInstances = list;
      launcherScanLoaded = true;
    } catch (e) {
      if (seq !== launcherScanSeq) return;
      launcherScanError = String(e?.message || e);
      launcherScanLoaded = true;
    } finally {
      if (seq === launcherScanSeq) launcherScanning = false;
    }
  }

  async function browseLauncherFolder() {
    try {
      const dir = await pickDirectory({ title: "Select a Prism Launcher / ATLauncher instance, instances folder, or launcher folder" });
      if (!dir) return;
      await loadLauncherInstances(dir);
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not scan folder");
    }
  }

  function applyLauncherAnalysis(analysis) {
    launcherAnalysis = analysis;
    const inc = {};
    for (const m of analysis.mods || []) inc[m.fileName] = !m.remove;
    launcherIncluded = inc;
    launcherAnalysisError = "";
    launcherAnalysisLoading = false;
    if (analysis.instance) {
      selectedLauncherInstance = analysis.instance;
      if (name === "My Minecraft Server" || !name.trim()) name = (analysis.instance.name || "Imported Server").slice(0, 60);
      pickJavaForRequirement(recommendedJava(analysis.instance.mcVersion), true);
    }
  }

  async function chooseLauncherInstance(inst) {
    if (!inst) return;
    if (!inst.supported) {
      toast(inst.issue || "This launcher instance is not supported.", "warn");
      return;
    }
    selectedLauncherInstance = inst;
    launcherAnalysis = null;
    launcherAnalysisError = "";
    launcherIncluded = {};
    launcherFilter = "all";
    launcherReviewQuery = "";
    stepId = "modReview";
    if (name === "My Minecraft Server" || !name.trim()) name = (inst.name || "Imported Server").slice(0, 60);
    pickJavaForRequirement(recommendedJava(inst.mcVersion), true);
    const cached = launcherAnalysisCache[inst.path];
    if (cached) {
      applyLauncherAnalysis(cached);
      return;
    }
    launcherAnalysisLoading = true;
    launcherScanProgress = { percent: 0, message: "Starting launcher instance analysis…", stage: "metadata" };
    const seq = ++launcherAnalysisSeq;
    stopScanListener();
    try {
      unlistenScan = await onEvent("launcher-scan-progress", (p) => {
        if (seq === launcherAnalysisSeq && p.path === inst.path) {
          launcherScanProgress = { percent: p.percent ?? 0, message: p.message || "", stage: p.stage || "" };
        }
      });
      if (seq !== launcherAnalysisSeq) {
        stopScanListener();
        return;
      }
      const analysis = await api.analyzeLauncherInstance(inst.path);
      if (seq !== launcherAnalysisSeq) return;
      launcherAnalysisCache = { ...launcherAnalysisCache, [inst.path]: analysis };
      applyLauncherAnalysis(analysis);
    } catch (e) {
      if (seq !== launcherAnalysisSeq) return;
      launcherAnalysisError = String(e?.message || e);
    } finally {
      if (seq === launcherAnalysisSeq) {
        launcherAnalysisLoading = false;
        stopScanListener();
      }
    }
  }

  function retryLauncherAnalysis() {
    if (!selectedLauncherInstance) return;
    const copy = { ...launcherAnalysisCache };
    delete copy[selectedLauncherInstance.path];
    launcherAnalysisCache = copy;
    chooseLauncherInstance(selectedLauncherInstance);
  }

  function toggleLauncherMod(m) {
    launcherIncluded = { ...launcherIncluded, [m.fileName]: !launcherIncluded[m.fileName] };
  }

  function resetLauncherSelection() {
    if (!launcherAnalysis) return;
    const inc = {};
    for (const m of launcherAnalysis.mods) inc[m.fileName] = !m.remove;
    launcherIncluded = inc;
  }

  function keepAllLauncherMods() {
    if (!launcherAnalysis) return;
    const inc = {};
    for (const m of launcherAnalysis.mods) inc[m.fileName] = true;
    launcherIncluded = inc;
  }

  function launcherDecisionMeta(decision) {
    switch (decision) {
      case "client-only": return { label: "Client-only", cls: "bg-red-500/10 text-red-300" };
      case "duplicate": return { label: "Duplicate", cls: "bg-amberx-400/10 text-amberx-400" };
      case "wrong-loader": return { label: "Loader mismatch", cls: "bg-orange-400/10 text-orange-300" };
      case "keep": return { label: "Compatible", cls: "bg-fable-500/10 text-fable-400" };
      default: return { label: "Unverified", cls: "bg-sky-400/10 text-sky-300" };
    }
  }

  // ---------------- Existing server folder import ----------------

  function formatImportBytes(bytes) {
    return formatBytes(bytes || 0);
  }

  async function pickExistingFolder() {
    if (existingBusy) return;
    existingError = "";
    try {
      const dir = await pickDirectory({
        title: "Select an existing Minecraft server folder",
        mockPath: "mock://existing-server",
      });
      if (!dir) return;
      existingPath = dir;
      existingScriptOverride = null;
      await inspectExistingFolder(null, false);
    } catch (e) {
      existingError = String(e?.message || e);
    }
  }

  async function inspectExistingFolder(scriptOverride = existingScriptOverride, keepOnError = false) {
    if (!existingPath) return;
    existingBusy = true;
    existingError = "";
    if (!keepOnError) existingInfo = null;
    try {
      const info = await api.inspectExistingServer(existingPath, scriptOverride || null);
      existingInfo = info;
      existingScriptOverride = scriptOverride || null;
      if (info.supported) {
        name = (info.name || "Imported Server").slice(0, 60);
        if (info.port && Number(info.port) > 0) port = Number(info.port);
        eula = !!info.eulaAccepted;
        pickJavaForRequirement(recommendedJava(info.mcVersion), true);
      }
    } catch (e) {
      existingError = String(e?.message || e);
      if (!keepOnError) {
        existingInfo = null;
        existingScriptOverride = null;
      }
    } finally {
      existingBusy = false;
    }
  }

  async function useExistingScript(scriptName) {
    if (!scriptName || existingBusy) return;
    await inspectExistingFolder(scriptName, true);
  }

  async function chooseExistingScript() {
    if (existingBusy) return;
    existingError = "";
    try {
      const picked = await pickFiles({
        title: "Select the server's startup script",
        multiple: false,
        filters: [{ name: "Startup script", extensions: ["sh", "bat", "cmd", "command"] }],
      });
      if (!picked) return;
      const scriptPath = Array.isArray(picked) ? picked[0] : picked;
      await inspectExistingFolder(scriptPath, true);
    } catch (e) {
      existingError = String(e?.message || e);
    }
  }

  async function clearExistingScriptOverride() {
    if (existingBusy) return;
    await inspectExistingFolder(null, true);
  }

  // ---------------- Navigation ----------------

  async function next() {
    if (stepId === "software") {
      stepId = "version";
    } else if (stepId === "version") {
      stepId = "configure";
      pickJavaForRequirement(requiredJava);
    } else if (stepId === "modpack") {
      if (selectedPack) {
        stepId = "packVersion";
        if (!packVersions.length) await loadPackVersions();
      }
    } else if (stepId === "packVersion") {
      stepId = "configure";
      pickJavaForRequirement(recommendedJava(packMc));
    } else if (stepId === "import") {
      stepId = "configure";
    } else if (stepId === "launcher") {
      if (selectedLauncherInstance) await chooseLauncherInstance(selectedLauncherInstance);
    } else if (stepId === "modReview") {
      if (launcherAnalysis) {
        stepId = "configure";
        pickJavaForRequirement(recommendedJava(effectiveMc));
      }
    } else if (stepId === "existing") {
      if (existingInfo && existingInfo.supported) {
        stepId = "configure";
        pickJavaForRequirement(recommendedJava(existingInfo.mcVersion));
      }
    } else if (stepId === "configure") {
      await startInstall();
    }
  }

  function back() {
    if (creating) return;
    error = null;
    if (stepId === "version") stepId = "software";
    else if (stepId === "configure") stepId = mode === "software" ? "version" : mode === "modpack" ? "packVersion" : mode === "launcher" ? "modReview" : mode === "existing" ? "existing" : "import";
    else if (stepId === "packVersion") stepId = "modpack";
    else if (stepId === "modReview") {
      launcherAnalysisSeq++;
      stopScanListener();
      launcherAnalysisLoading = false;
      stepId = "launcher";
    } else if (stepId === "install") {
      createdServer = null;
      stepId = "configure";
    }
  }

  function goToStep(id) {
    if (creating || createdServer) return;
    const target = steps.findIndex((s) => s.id === id);
    if (target >= 0 && target < stepIndex) {
      error = null;
      stepId = id;
    }
  }

  // ---------------- Configure helpers ----------------

  function applyMemorySlider(value) {
    const v = Math.round(Number(value) / 256) * 256;
    memMax = Math.max(256, Math.min(maxAlloc, v));
    if (memMin > memMax) memMin = memMax;
  }
  function applyPreset(preset) {
    if (preset.id === "proxy" && !isProxy(effectiveLoader)) {
      // still allow; the user can choose any flags
    }
    jvmArgs = jvmArgs.trim() ? `${jvmArgs.trim()} ${preset.flags}` : preset.flags;
  }
  function selectJavaPreset(v) {
    javaTouched = true;
    if (v === "__custom__") {
      javaCustom = true;
    } else {
      javaCustom = false;
      javaPath = v;
    }
  }
  async function testCustomJava() {
    javaTesting = true;
    customJavaError = "";
    customJavaInfo = null;
    try {
      customJavaInfo = await api.probeJava(customJavaPath.trim());
    } catch (e) {
      customJavaError = String(e?.message || e);
    } finally {
      javaTesting = false;
    }
  }

  // ---------------- Install ----------------

  function buildRequest(id) {
    const loader = effectiveLoader;
    return {
      id,
      name: name.trim(),
      loader,
      loaderVersion: effectiveLoaderVersion || null,
      mcVersion: effectiveMc,
      javaPath: effectiveJavaPath,
      javaMajor: chosenJava?.major ?? null,
      memoryMinMb: Number(memMin) || Number(memMax),
      memoryMaxMb: Number(memMax),
      port: Number(port),
      eulaAccepted: eula,
      jvmArgs: jvmArgs.trim(),
      modpackVersionId: mode === "modpack" ? selectedPackVersion?.id || null : null,
      modpackProjectId: mode === "modpack" ? selectedPack?.projectId || null : null,
      modpackTitle: mode === "modpack" ? selectedPack?.title || null : null,
      modpackVersionNumber: mode === "modpack" ? selectedPackVersion?.versionNumber || null : null,
      modpackIconUrl: mode === "modpack" ? selectedPack?.iconUrl || null : null,
      localModpackPath: mode === "import" ? importPath : null,
      launcherInstancePath: mode === "launcher" ? selectedLauncherInstance?.path || null : null,
      launcherSelectedMods: mode === "launcher" && launcherAnalysis
        ? launcherAnalysis.mods.filter((m) => launcherIncluded[m.fileName]).map((m) => m.fileName)
        : null,
    };
  }

  function buildExistingImportRequest(id) {
    return {
      id,
      name: name.trim(),
      sourcePath: existingInfo?.path || existingPath,
      mode: importMode,
      javaPath: effectiveJavaPath,
      memoryMinMb: Number(memMin) || Number(memMax),
      memoryMaxMb: Number(memMax),
      port: Number(port),
      eulaAccepted: eula,
      jvmArgs: jvmArgs.trim(),
      startupScript: existingScriptOverride || null,
    };
  }

  async function startInstall() {
    if (!configValid || creating) return;
    const id = (crypto.randomUUID && crypto.randomUUID()) || `srv-${Date.now()}-${Math.floor(Math.random() * 1e6)}`;
    const myGeneration = ++generation;
    error = null;
    createdServer = null;
    creating = true;
    progress = { percent: 0, stage: "prepare", message: "Starting…", indeterminate: false };
    progressServerId = id;
    stepId = "install";
    stopListening();
    try {
      unlistenProgress = await onEvent("install-progress", (payload) => {
        if (payload.serverId !== progressServerId) return;
        progress = {
          percent: payload.percent ?? progress.percent,
          stage: payload.stage || "",
          message: payload.message || "",
          indeterminate: !!payload.indeterminate,
        };
      });
      if (myGeneration !== generation) return;
      const cfg = mode === "existing"
        ? await api.importExistingServer(buildExistingImportRequest(id))
        : await api.createServer(buildRequest(id));
      if (myGeneration !== generation) return;
      createdServer = cfg;
      progress = { percent: 100, stage: "done", message: mode === "existing" ? "Existing server imported successfully" : "Server created successfully", indeterminate: false };
      upsertServer(cfg);
      refreshRuntimes();
      toast(`${cfg.name} was ${mode === "existing" ? "imported" : "installed"} and is ready to start.`, "success", mode === "existing" ? "Server imported" : "Server created");
    } catch (e) {
      if (myGeneration !== generation) return;
      error = String(e?.message || e);
    } finally {
      if (myGeneration === generation) creating = false;
      stopListening();
    }
  }

  function openCreated() {
    if (!createdServer) return;
    const id = createdServer.id;
    closeWizard();
    navigate({ name: "server", serverId: id, tab: "overview" });
  }

  function createAnother() {
    const prefill = null;
    resetFlowState();
    createdServer = null;
    error = null;
    name = "My Minecraft Server";
    handleOpen(prefill);
  }

  onDestroy(() => {
    launcherAnalysisSeq++;
    launcherScanSeq++;
    stopListening();
    if (packSearchTimer) clearTimeout(packSearchTimer);
  });
</script>

<Modal show={$wizard.open} size="xl" onClose={requestClose} closable={!creating || !!error || !!createdServer} padding={false} showFooter={stepId !== "install"}>
  <svelte:fragment slot="header">
    <div class="flex items-center gap-3">
      <div class="flex h-9 w-9 items-center justify-center rounded-xl bg-fable-500/10 text-fable-400 ring-1 ring-fable-500/25">
        <Server size={18} />
      </div>
      <div>
        <h2 class="text-base font-semibold text-white">Create a new server</h2>
        <p class="text-xs text-slate-500">Pick your software, configure resources, and Fable handles the rest.</p>
      </div>
    </div>
  </svelte:fragment>

  <!-- Stepper -->
  <div class="border-b border-ink-700/70 bg-ink-900/40 px-5 py-3">
    <div class="flex items-center gap-1 overflow-x-auto">
      {#each steps as s, i}
        <button
          class="flex items-center gap-2 rounded-lg px-2 py-1 text-xs font-medium transition-colors {i === stepIndex ? 'text-white' : i < stepIndex ? 'text-slate-300 hover:bg-ink-750' : 'text-slate-600'}"
          disabled={i >= stepIndex || creating || !!createdServer}
          on:click={() => goToStep(s.id)}
        >
          <span class="flex h-5 w-5 items-center justify-center rounded-full text-[10px] font-bold {i < stepIndex ? 'bg-fable-500 text-ink-950' : i === stepIndex ? 'bg-fable-500 text-ink-950 ring-4 ring-fable-500/15' : 'bg-ink-700 text-slate-500'}">
            {#if i < stepIndex}<Check size={12} strokeWidth={3} />{:else}{i + 1}{/if}
          </span>
          {s.label}
        </button>
        {#if i < steps.length - 1}
          <div class="h-px w-5 shrink-0 {i < stepIndex ? 'bg-fable-500/60' : 'bg-ink-700'}"></div>
        {/if}
      {/each}
    </div>
  </div>

  <div class="min-h-[480px] p-5">
    <!-- STEP: SOFTWARE -->
    {#if stepId === "software"}
      <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div class="inline-flex rounded-lg border border-ink-700 bg-ink-900 p-0.5">
          <button class="rounded-md px-3 py-1.5 text-xs font-medium {mode === 'software' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => switchMode("software")}>Server software</button>
          <button class="rounded-md px-3 py-1.5 text-xs font-medium {mode === 'modpack' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => switchMode("modpack")}>Modrinth modpack</button>
          <button class="rounded-md px-3 py-1.5 text-xs font-medium {mode === 'import' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => switchMode("import")}>Import .mrpack</button>
          <button class="rounded-md px-3 py-1.5 text-xs font-medium {mode === 'launcher' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => switchMode("launcher")}>Launcher instance</button>
          <button class="rounded-md px-3 py-1.5 text-xs font-medium {mode === 'existing' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => switchMode("existing")}>Existing server</button>
        </div>
        <span class="text-xs text-slate-500">New servers, modpacks, Prism/ATLauncher instances &amp; existing server folders</span>
      </div>

      {#each ["Vanilla", "Plugins", "Modded", "Proxies"] as group}
        <div class="mb-4">
          <div class="mb-2 flex items-center gap-2">
            <h3 class="text-[11px] font-semibold uppercase tracking-wider text-slate-500">{group}</h3>
            <span class="h-px flex-1 bg-ink-700/60"></span>
            {#if group === "Plugins"}<span class="text-[11px] text-slate-600">Run Bukkit, Spigot & Paper plugins</span>{/if}
            {#if group === "Modded"}<span class="text-[11px] text-slate-600">Run mods and modpacks</span>{/if}
            {#if group === "Proxies"}<span class="text-[11px] text-slate-600">Link multiple servers together</span>{/if}
          </div>
          <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
            {#each LOADERS.filter((l) => l.group === group) as l}
              <button
                class="group relative flex items-start gap-3 rounded-xl border p-3 text-left transition-all {selectedLoader === l.id ? 'border-fable-500/60 bg-fable-500/[0.06] shadow-[0_0_0_1px_rgba(69,216,124,0.15)]' : 'border-ink-700 bg-ink-800/60 hover:border-ink-500 hover:bg-ink-800'}"
                on:click={() => chooseLoader(l.id)}
              >
                <LoaderBadge loader={l.id} size="md" />
                <div class="min-w-0 flex-1">
                  <div class="flex items-center justify-between gap-1">
                    <span class="text-sm font-semibold text-slate-100">{l.name}</span>
                    {#if selectedLoader === l.id}<Check size={15} class="shrink-0 text-fable-400" />{/if}
                  </div>
                  <p class="mt-0.5 text-[11px] font-medium text-slate-500">{l.tagline}</p>
                  <p class="mt-1.5 line-clamp-2 text-[11.5px] leading-relaxed text-slate-500">{l.description}</p>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/each}
    {/if}

    <!-- STEP: MINECRAFT + LOADER VERSION -->
    {#if stepId === "version"}
      <div class="mb-4 flex items-center gap-3">
        <LoaderBadge loader={selectedLoader} size="md" showName />
        <span class="chip">Minecraft version</span>
        <span class="ml-auto text-xs text-slate-500">All versions are fetched live from official sources.</span>
      </div>
      {#if loadingGameVersions}
        <div class="flex flex-col items-center justify-center py-20 text-slate-400">
          <Loader2 size={24} class="mb-3 animate-spin text-fable-400" />
          <p class="text-sm">Fetching {loaderName(selectedLoader)} versions…</p>
        </div>
      {:else if gameVersionsError}
        <div class="rounded-xl border border-red-500/25 bg-red-500/5 p-5 text-center">
          <AlertTriangle size={22} class="mx-auto mb-2 text-red-400" />
          <p class="text-sm text-slate-200">Could not load versions</p>
          <p class="mx-auto mt-1 max-w-md break-words text-xs text-slate-500">{gameVersionsError}</p>
          <button class="btn btn-secondary btn-sm mt-3" on:click={() => loadGameVersions(selectedLoader)}><RefreshCw size={13} /> Retry</button>
        </div>
      {:else}
        <div class="grid gap-4 md:grid-cols-[1.15fr_0.85fr]">
          <div class="rounded-xl border border-ink-700 bg-ink-900/50">
            <div class="flex items-center gap-2 border-b border-ink-700/70 p-2.5">
              <div class="relative flex-1">
                <Search size={14} class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-500" />
                <input class="input input-sm pl-8" placeholder="Search Minecraft versions…" bind:value={versionSearch} />
              </div>
              <button class="btn btn-ghost btn-sm {showSnapshots ? 'text-fable-400' : ''}" on:click={() => (showSnapshots = !showSnapshots)} title="Show snapshots, pre-releases and unsupported builds">
                {showSnapshots ? "Hide snapshots" : "Show snapshots"}
              </button>
            </div>
            <div class="h-[330px] overflow-y-auto p-1.5">
              {#if visibleGameVersions.length === 0}
                <div class="px-3 py-10 text-center text-xs text-slate-500">No versions match your search.</div>
              {/if}
              {#each visibleGameVersions.slice(0, 160) as v (v.id)}
                <button
                  class="flex w-full items-center justify-between gap-2 rounded-lg px-3 py-2 text-left text-sm transition-colors {mcVersion === v.id ? 'bg-fable-500/10 text-white ring-1 ring-inset ring-fable-500/35' : 'text-slate-300 hover:bg-ink-800'}"
                  on:click={() => selectMc(v.id)}
                >
                  <span class="flex items-center gap-2.5">
                    <span class="flex h-4 w-4 items-center justify-center rounded-full border {mcVersion === v.id ? 'border-fable-400 bg-fable-500' : 'border-ink-500'}">
                      {#if mcVersion === v.id}<span class="h-1.5 w-1.5 rounded-full bg-ink-950"></span>{/if}
                    </span>
                    <span class="font-medium">{v.id}</span>
                  </span>
                  <span class="flex items-center gap-1.5">
                    {#if v.javaMin}<span class="badge bg-ink-750 text-slate-400">Java {v.javaMin}+</span>{/if}
                    <span class="badge {v.kind === 'release' ? 'bg-fable-500/10 text-fable-400' : 'bg-amberx-400/10 text-amberx-400'}">{v.label || v.kind}</span>
                  </span>
                </button>
              {/each}
              {#if visibleGameVersions.length > 160}
                <p class="px-3 py-2 text-center text-[11px] text-slate-600">Showing 160 of {visibleGameVersions.length} versions — search to narrow down.</p>
              {/if}
            </div>
          </div>

          <div class="space-y-3">
            <div class="rounded-xl border border-ink-700 bg-ink-900/50 p-4">
              <div class="flex items-center justify-between">
                <h3 class="panel-title">{loaderName(selectedLoader)} build</h3>
                {#if loadingBuilds}<Loader2 size={14} class="animate-spin text-slate-500" />{/if}
              </div>
              <p class="hint mt-1">For Minecraft <span class="font-medium text-slate-300">{mcVersion || "—"}</span></p>
              {#if buildingError}
                <div class="mt-3 rounded-lg border border-red-500/20 bg-red-500/5 px-3 py-2 text-xs text-red-300">{buildingError}</div>
              {:else if loadingBuilds}
                <div class="mt-3 h-9 skeleton"></div>
              {:else if builds.length}
                <select class="select mt-3" bind:value={loaderBuild}>
                  {#each builds as b (b.id)}
                    <option value={b.id}>{b.label}{b.stable ? "" : " · beta"}</option>
                  {/each}
                </select>
                <p class="hint mt-2">Pinned to build <span class="font-mono text-slate-400">{loaderBuild}</span>. To switch Minecraft or loader versions later, create a new server.</p>
              {:else}
                <p class="hint mt-3">Select a Minecraft version to list builds.</p>
              {/if}
            </div>

            <div class="rounded-xl border border-ink-700 bg-ink-900/50 p-4">
              <div class="flex items-center gap-2 text-sm font-semibold text-slate-100"><Cpu size={15} class="text-fable-400" /> Java requirement</div>
              {#if requiredJava}
                <p class="mt-2 text-xs leading-relaxed text-slate-400">Minecraft <span class="font-medium text-slate-200">{mcVersion}</span> requires <span class="font-semibold text-slate-200">Java {requiredJava}</span> or newer.</p>
                {#if $meta?.java?.length}
                  {#if javaTooOld}
                    <div class="mt-2 flex items-start gap-2 rounded-lg border border-amberx-400/25 bg-amberx-400/5 px-2.5 py-2 text-[11.5px] text-amberx-400">
                      <AlertTriangle size={14} class="mt-0.5 shrink-0" /> No suitable Java {requiredJava}+ was detected. Install it, then choose its path in the next step.
                    </div>
                  {:else}
                    <p class="mt-1.5 text-[11.5px] text-fable-400">Selected: {javaLabel(chosenJava)}</p>
                  {/if}
                {:else}
                  <p class="mt-2 text-[11.5px] text-amberx-400">No Java installation detected automatically — you can enter its path in the next step.</p>
                {/if}
              {:else}
                <p class="mt-2 text-xs text-slate-500">No specific Java version requirement is known for this version.</p>
              {/if}
            </div>

            {#if selectedLoader === "folia"}
              <div class="rounded-xl border border-amberx-400/20 bg-amberx-400/5 p-3 text-[11.5px] leading-relaxed text-amberx-400">
                Folia uses regionised multithreading. Standard Paper plugins may not be compatible — look for plugins marked Folia-compatible.
              </div>
            {/if}
            {#if isProxy(selectedLoader)}
              <div class="rounded-xl border border-sky-400/20 bg-sky-400/5 p-3 text-[11.5px] leading-relaxed text-sky-300">
                {loaderName(selectedLoader)} is a proxy. Configure listeners and backend servers in its config files after creating it.
              </div>
            {/if}
          </div>
        </div>
      {/if}
    {/if}

    <!-- STEP: MODPACK SEARCH -->
    {#if stepId === "modpack"}
      <div class="mb-4 inline-flex rounded-lg border border-ink-700 bg-ink-900 p-0.5">
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("software")}>Server software</button>
        <button class="rounded-md bg-ink-700 px-3 py-1.5 text-xs font-medium text-white" on:click={() => switchMode("modpack")}>Modrinth modpack</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("import")}>Import .mrpack</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("launcher")}>Launcher instance</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("existing")}>Existing server</button>
      </div>
      <div class="relative mb-4">
        <Search size={16} class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-slate-500" />
        <input class="input py-2.5 pl-10 pr-10 text-sm" placeholder="Search server modpacks on Modrinth (e.g. Better MC, ATM, Create…)" bind:value={packQuery} on:input={onPackQueryInput} />
        {#if packSearching}<Loader2 size={16} class="absolute right-3.5 top-1/2 -translate-y-1/2 animate-spin text-fable-400" />{/if}
      </div>
      {#if packSearchError}
        <div class="rounded-xl border border-red-500/25 bg-red-500/5 p-5 text-center">
          <AlertTriangle size={22} class="mx-auto mb-2 text-red-400" />
          <p class="text-sm text-slate-200">Modrinth search failed</p>
          <p class="mt-1 break-words text-xs text-slate-500">{packSearchError}</p>
          <button class="btn btn-secondary btn-sm mt-3" on:click={() => searchPacks(true)}><RefreshCw size={13} /> Retry</button>
        </div>
      {:else if packSearching && packHits.length === 0}
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {#each Array(6) as _}
            <div class="flex gap-3 rounded-xl border border-ink-700 bg-ink-850 p-3.5">
              <div class="h-12 w-12 skeleton"></div>
              <div class="flex-1 space-y-2"><div class="h-4 w-2/3 skeleton"></div><div class="h-3 w-full skeleton"></div><div class="h-3 w-4/5 skeleton"></div></div>
            </div>
          {/each}
        </div>
      {:else if packHits.length === 0}
        <div class="py-16 text-center">
          <Package size={26} class="mx-auto mb-3 text-slate-600" />
          <p class="text-sm text-slate-300">No server modpacks found</p>
          <p class="mt-1 text-xs text-slate-500">Try a different search. Client-only modpacks are hidden automatically.</p>
        </div>
      {:else}
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {#each packHits as hit (hit.projectId)}
            <button class="group flex items-start gap-3 rounded-xl border border-ink-700 bg-ink-800/50 p-3.5 text-left transition-all hover:border-fable-500/40 hover:bg-ink-800" on:click={() => pickPack(hit)}>
              {#if hit.iconUrl}
                <img src={hit.iconUrl} alt="" class="h-12 w-12 shrink-0 rounded-xl bg-ink-900 object-cover ring-1 ring-ink-600" loading="lazy" />
              {:else}
                <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl bg-ink-750 text-slate-500 ring-1 ring-ink-600"><Package size={20} /></div>
              {/if}
              <div class="min-w-0 flex-1">
                <div class="flex items-start justify-between gap-2">
                  <h3 class="truncate text-sm font-semibold text-slate-100 group-hover:text-white">{hit.title}</h3>
                  <ArrowRight size={15} class="mt-0.5 shrink-0 text-slate-600 transition-all group-hover:translate-x-0.5 group-hover:text-fable-400" />
                </div>
                <p class="mt-0.5 line-clamp-2 text-[11.5px] leading-relaxed text-slate-500">{hit.description}</p>
                <div class="mt-2 flex flex-wrap items-center gap-1.5 text-[10.5px] text-slate-500">
                  <span class="inline-flex items-center gap-1"><Download size={11} /> {formatNumber(hit.downloads)}</span>
                  <span>·</span>
                  <span>{hit.author}</span>
                  {#if hit.categories?.includes("fabric")}<span class="badge bg-ink-750 text-slate-400">Fabric</span>{/if}
                  {#if hit.categories?.includes("forge")}<span class="badge bg-ink-750 text-slate-400">Forge</span>{/if}
                  {#if hit.categories?.includes("neoforge")}<span class="badge bg-ink-750 text-slate-400">NeoForge</span>{/if}
                  {#if hit.categories?.includes("quilt")}<span class="badge bg-ink-750 text-slate-400">Quilt</span>{/if}
                </div>
              </div>
            </button>
          {/each}
        </div>
        {#if packHits.length < packTotal}
          <div class="mt-4 flex justify-center">
            <button class="btn btn-secondary btn-sm" disabled={packSearching} on:click={() => searchPacks(false)}>
              {#if packSearching}<Loader2 size={13} class="animate-spin" />{/if} Load more ({packHits.length} of {packTotal})
            </button>
          </div>
        {/if}
      {/if}
    {/if}

    <!-- STEP: MODPACK VERSION -->
    {#if stepId === "packVersion"}
      {#if selectedPack}
        <div class="mb-4 flex items-start gap-3 rounded-xl border border-ink-700 bg-ink-900/50 p-3.5">
          {#if selectedPack.iconUrl}
            <img src={selectedPack.iconUrl} alt="" class="h-11 w-11 rounded-xl object-cover ring-1 ring-ink-600" />
          {:else}
            <div class="flex h-11 w-11 items-center justify-center rounded-xl bg-ink-750 text-slate-500 ring-1 ring-ink-600"><Package size={18} /></div>
          {/if}
          <div class="min-w-0 flex-1">
            <h3 class="text-sm font-semibold text-white">{selectedPack.title}</h3>
            <p class="line-clamp-1 text-xs text-slate-500">{selectedPack.description}</p>
          </div>
          <button class="btn btn-ghost btn-sm" on:click={() => (stepId = "modpack")}><ArrowLeft size={13} /> Change pack</button>
        </div>
      {/if}
      {#if packVersionsLoading}
        <div class="space-y-2">
          {#each Array(4) as _}<div class="h-[62px] skeleton"></div>{/each}
        </div>
      {:else if packVersionsError}
        <div class="rounded-xl border border-red-500/25 bg-red-500/5 p-5 text-center">
          <AlertTriangle size={22} class="mx-auto mb-2 text-red-400" />
          <p class="text-sm text-slate-200">Could not load modpack versions</p>
          <p class="mt-1 break-words text-xs text-slate-500">{packVersionsError}</p>
          <button class="btn btn-secondary btn-sm mt-3" on:click={loadPackVersions}><RefreshCw size={13} /> Retry</button>
        </div>
      {:else}
        <div class="mb-2 flex items-center justify-between">
          <h3 class="panel-title">Choose a version</h3>
          <span class="text-xs text-slate-500">{packVersions.length} versions · newest first</span>
        </div>
        <div class="max-h-[360px] space-y-1.5 overflow-y-auto pr-1">
          {#each packVersions as v (v.id)}
            {@const supported = loaderSupportedByVersion(v)}
            <button
              class="flex w-full items-start gap-3 rounded-xl border px-3.5 py-3 text-left transition-all {selectedPackVersion?.id === v.id ? 'border-fable-500/50 bg-fable-500/[0.06]' : 'border-ink-700 bg-ink-800/40 hover:border-ink-500 hover:bg-ink-800'} {!supported ? 'opacity-55' : ''}"
              on:click={() => choosePackVersion(v)}
            >
              <span class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border {selectedPackVersion?.id === v.id ? 'border-fable-400 bg-fable-500' : 'border-ink-500'}">
                {#if selectedPackVersion?.id === v.id}<span class="h-1.5 w-1.5 rounded-full bg-ink-950"></span>{/if}
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="text-sm font-semibold text-slate-100">{v.name}</span>
                  <span class="badge {v.versionType === 'release' ? 'bg-fable-500/10 text-fable-400' : v.versionType === 'beta' ? 'bg-amberx-400/10 text-amberx-400' : 'bg-red-500/10 text-red-300'}">{v.versionType}</span>
                  {#if !supported}<span class="badge bg-ink-700 text-slate-400">No supported server loader</span>{/if}
                </div>
                <div class="mt-1.5 flex flex-wrap items-center gap-1.5 text-[11px] text-slate-500">
                  <span class="font-mono text-slate-400">{v.versionNumber}</span>
                  <span>·</span>
                  <span>{v.gameVersions?.[0] || "?"}{v.gameVersions?.length > 1 ? ` +${v.gameVersions.length - 1}` : ""}</span>
                  <span>·</span>
                  <span>{v.loaders?.join(", ")}</span>
                  <span>·</span>
                  <span>{formatNumber(v.downloads)} downloads</span>
                </div>
              </div>
              {#if selectedPackVersion?.id === v.id && supported}
                <Check size={16} class="mt-1 shrink-0 text-fable-400" />
              {/if}
            </button>
          {/each}
        </div>
      {/if}
    {/if}

    <!-- STEP: IMPORT MRPACK -->
    {#if stepId === "import"}
      <div class="mb-4 inline-flex rounded-lg border border-ink-700 bg-ink-900 p-0.5">
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("software")}>Server software</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("modpack")}>Modrinth modpack</button>
        <button class="rounded-md bg-ink-700 px-3 py-1.5 text-xs font-medium text-white" on:click={() => switchMode("import")}>Import .mrpack</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("launcher")}>Launcher instance</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("existing")}>Existing server</button>
      </div>
      <button
        class="group flex w-full flex-col items-center justify-center rounded-2xl border-2 border-dashed border-ink-600 bg-ink-900/40 px-6 py-10 text-center transition-colors hover:border-fable-500/50 hover:bg-fable-500/[0.03]"
        on:click={pickImportFile}
        disabled={importBusy}
      >
        {#if importBusy}
          <Loader2 size={28} class="mb-3 animate-spin text-fable-400" />
          <p class="text-sm font-medium text-slate-200">Reading modpack…</p>
        {:else}
          <div class="mb-3 flex h-12 w-12 items-center justify-center rounded-2xl bg-ink-800 text-slate-400 ring-1 ring-ink-600 transition-colors group-hover:text-fable-400">
            <FileArchive size={22} />
          </div>
          <p class="text-sm font-medium text-slate-200">{importPath ? "Choose a different .mrpack file" : "Choose a .mrpack file"}</p>
          <p class="mt-1 max-w-md text-xs leading-relaxed text-slate-500">Modrinth modpack archives work out of the box. Fable reads the manifest, installs the correct loader and Minecraft version, downloads every server-side mod and applies the overrides.</p>
        {/if}
      </button>

      {#if importError}
        <div class="mt-3 flex items-start gap-2 rounded-xl border border-red-500/25 bg-red-500/5 px-3.5 py-3 text-xs leading-relaxed text-red-300">
          <AlertTriangle size={15} class="mt-0.5 shrink-0" /> <span class="break-words">{importError}</span>
        </div>
      {/if}

      {#if importInfo}
        <div class="mt-4 rounded-xl border border-ink-700 bg-ink-900/50 p-4">
          <div class="flex items-start gap-3">
            <LoaderBadge loader={importInfo.loader || "vanilla"} size="lg" />
            <div class="min-w-0 flex-1">
              <h3 class="text-base font-semibold text-white">{importInfo.name}</h3>
              <p class="mt-0.5 text-xs text-slate-500">Version {importInfo.versionId} {importInfo.summary ? `— ${importInfo.summary}` : ""}</p>
              <div class="mt-3 flex flex-wrap gap-2">
                <span class="chip">{loaderName(importInfo.loader)} {importInfo.loaderVersion || ""}</span>
                <span class="chip">Minecraft {importInfo.mcVersion}</span>
                <span class="chip">{importInfo.serverFileCount} server files</span>
                {#if importInfo.fileCount !== importInfo.serverFileCount}<span class="chip">{importInfo.fileCount - importInfo.serverFileCount} client-only skipped</span>{/if}
                {#if importInfo.hasOverrides}<span class="chip">Includes overrides</span>{/if}
              </div>
              <p class="mt-3 truncate font-mono text-[11px] text-slate-600">{importPath}</p>
            </div>
          </div>
        </div>
      {/if}
    {/if}

    <!-- STEP: LAUNCHER INSTANCE (Prism Launcher / ATLauncher) -->
    {#if stepId === "launcher"}
      <div class="mb-4 inline-flex flex-wrap rounded-lg border border-ink-700 bg-ink-900 p-0.5">
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("software")}>Server software</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("modpack")}>Modrinth modpack</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("import")}>Import .mrpack</button>
        <button class="rounded-md bg-ink-700 px-3 py-1.5 text-xs font-medium text-white" on:click={() => switchMode("launcher")}>Launcher instance</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("existing")}>Existing server</button>
      </div>

      <div class="mb-4 flex flex-wrap items-start justify-between gap-3">
        <div class="max-w-2xl">
          <h3 class="flex items-center gap-2 text-sm font-semibold text-white"><Laptop size={15} class="text-fable-400" /> Import from Prism Launcher or ATLauncher</h3>
          <p class="mt-1 text-xs leading-relaxed text-slate-500">Pick an installed client instance. Fable reads its loader and Minecraft version, checks every mod on Modrinth and <span class="text-slate-300">automatically removes client-only, duplicate and loader-incompatible jars</span> before copying the remaining mods and config folders into a new server. You can review and override every removal in the next step.</p>
        </div>
        <div class="flex shrink-0 items-center gap-2">
          <button class="btn btn-secondary btn-sm" disabled={launcherScanning} on:click={() => loadLauncherInstances()}>
            {#if launcherScanning}<Loader2 size={13} class="animate-spin" />{:else}<RefreshCw size={13} />{/if} Rescan
          </button>
          <button class="btn btn-secondary btn-sm" disabled={launcherScanning} on:click={browseLauncherFolder}><FolderOpen size={13} /> Browse folder…</button>
        </div>
      </div>

      {#if launcherScanLoaded && !launcherScanning && !launcherScanError && launcherSearchedPaths.length > 0}
        <div class="mb-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-slate-500">
          <span class="inline-flex items-center gap-1.5"><Search size={11} /> Scanned {launcherSearchedPaths.length} location{launcherSearchedPaths.length === 1 ? "" : "s"}:</span>
          {#each launcherSearchedPaths.slice(0, 4) as p}
            <span class="max-w-[260px] truncate rounded bg-ink-800 px-1.5 py-0.5 font-mono text-[10.5px] text-slate-400" title={p}>{p}</span>
          {/each}
          <span>· {launcherInstances.length} instance{launcherInstances.length === 1 ? "" : "s"} found</span>
        </div>
      {/if}

      {#if launcherInstances.length > 0}
        <div class="relative mb-3">
          <Search size={14} class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-slate-500" />
          <input class="input input-sm py-2 pl-9" placeholder="Search instances by name, launcher, loader, Minecraft version or path…" bind:value={launcherQuery} />
        </div>
      {/if}

      {#if launcherScanning}
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {#each Array(4) as _}
            <div class="flex items-start gap-3 rounded-xl border border-ink-700 bg-ink-850 p-4">
              <div class="h-10 w-10 skeleton"></div>
              <div class="flex-1 space-y-2"><div class="h-4 w-2/3 skeleton"></div><div class="h-3 w-1/2 skeleton"></div><div class="h-3 w-4/5 skeleton"></div></div>
            </div>
          {/each}
        </div>
      {:else if launcherScanError}
        <div class="rounded-xl border border-red-500/25 bg-red-500/5 p-5 text-center">
          <AlertTriangle size={22} class="mx-auto mb-2 text-red-400" />
          <p class="text-sm text-slate-200">Could not scan launcher instances</p>
          <p class="mx-auto mt-1 max-w-md break-words text-xs text-slate-500">{launcherScanError}</p>
          <div class="mt-3 flex justify-center gap-2">
            <button class="btn btn-secondary btn-sm" on:click={() => loadLauncherInstances()}><RefreshCw size={13} /> Retry</button>
            <button class="btn btn-secondary btn-sm" on:click={browseLauncherFolder}><FolderOpen size={13} /> Browse folder…</button>
          </div>
        </div>
      {:else if launcherInstances.length === 0}
        <div class="rounded-2xl border border-dashed border-ink-600 bg-ink-900/30 px-6 py-10 text-center">
          <div class="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-slate-400"><Laptop size={22} /></div>
          <h4 class="text-sm font-semibold text-slate-200">No launcher instances detected automatically</h4>
          <p class="mx-auto mt-2 max-w-xl text-xs leading-relaxed text-slate-500">Fable looks in the standard Prism Launcher and ATLauncher data folders on this computer. If your launcher is installed somewhere else (ATLauncher is portable), choose its <span class="font-medium text-slate-300">instances folder</span>, the launcher root folder, or an individual instance folder — Fable will detect the right format automatically.</p>
          <div class="mt-4 flex flex-wrap justify-center gap-2">
            <button class="btn btn-primary btn-sm" on:click={browseLauncherFolder}><FolderOpen size={13} /> Browse for an instance or instances folder…</button>
            <button class="btn btn-secondary btn-sm" on:click={() => loadLauncherInstances()}><RefreshCw size={13} /> Scan again</button>
          </div>
          <p class="mt-4 text-[11px] text-slate-600">Typical locations: <span class="font-mono">~/.local/share/PrismLauncher/instances</span> · <span class="font-mono">%APPDATA%\PrismLauncher\instances</span> · <span class="font-mono">~/ATLauncher/Instances</span></p>
        </div>
      {:else if filteredLauncherInstances.length === 0}
        <div class="py-12 text-center">
          <Search size={24} class="mx-auto mb-3 text-slate-600" />
          <p class="text-sm text-slate-300">No instances match “{launcherQuery}”</p>
          <button class="btn btn-secondary btn-sm mt-3" on:click={() => (launcherQuery = "")}>Clear search</button>
        </div>
      {:else}
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {#each filteredLauncherInstances as inst (inst.path)}
            <button
              class="group relative flex flex-col rounded-xl border p-4 text-left transition-all {inst.supported ? 'border-ink-700 bg-ink-800/50 hover:border-fable-500/50 hover:bg-ink-800' : 'cursor-not-allowed border-ink-700/70 bg-ink-900/40 opacity-65'}"
              disabled={!inst.supported}
              on:click={() => chooseLauncherInstance(inst)}
              title={inst.supported ? `Review and import ${inst.name}` : inst.issue || "Unsupported instance"}
            >
              <div class="flex items-start gap-3">
                <LoaderBadge loader={inst.loader || "vanilla"} size="md" />
                <div class="min-w-0 flex-1">
                  <div class="flex items-start justify-between gap-2">
                    <h4 class="truncate text-sm font-semibold text-slate-100 group-hover:text-white">{inst.name}</h4>
                    <span class="badge shrink-0 {inst.launcher === 'prism' ? 'bg-violet-400/10 text-violet-300' : 'bg-sky-400/10 text-sky-300'}">{inst.launcherName}</span>
                  </div>
                  <div class="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11.5px] text-slate-500">
                    {#if inst.loader}<span>{loaderName(inst.loader)}</span><span class="text-slate-700">•</span>{/if}
                    <span>MC {inst.mcVersion || "?"}</span>
                    {#if inst.loaderVersion}<span class="text-slate-700">•</span><span class="max-w-[130px] truncate font-mono text-[10.5px] text-slate-400">{inst.loaderVersion}</span>{/if}
                  </div>
                  {#if inst.packName}<div class="mt-1 truncate text-[11px] text-slate-500">Pack: <span class="text-slate-400">{inst.packName}</span>{#if inst.packVersion} · {inst.packVersion}{/if}</div>{/if}
                </div>
              </div>
              <div class="mt-3 flex flex-wrap items-center gap-1.5">
                <span class="chip !py-0.5"><Package size={11} /> {inst.modCount} mod{inst.modCount === 1 ? "" : "s"}</span>
                {#if inst.supported}
                  <span class="chip !border-fable-500/25 !bg-fable-500/[0.06] !text-fable-300"><ShieldCheck size={11} /> Auto-clean &amp; import</span>
                {:else}
                  <span class="badge bg-red-500/10 text-red-300"><AlertTriangle size={10} /> Unsupported</span>
                {/if}
              </div>
              {#if inst.issue}
                <p class="mt-2 rounded-lg border border-red-500/15 bg-red-500/5 px-2.5 py-1.5 text-[11px] leading-relaxed text-red-300">{inst.issue}</p>
              {/if}
              <div class="mt-2.5 flex items-center justify-between gap-2">
                <span class="min-w-0 flex-1 truncate font-mono text-[10px] text-slate-600" title={inst.path}>{inst.path}</span>
                {#if inst.supported}<span class="inline-flex shrink-0 items-center gap-1 text-[11px] font-medium text-slate-400 transition-all group-hover:translate-x-0.5 group-hover:text-fable-400">Review mods <ArrowRight size={12} /></span>{/if}
              </div>
            </button>
          {/each}
        </div>
      {/if}
    {/if}

    <!-- STEP: REVIEW LAUNCHER MODS -->
    {#if stepId === "modReview"}
      {#if selectedLauncherInstance}
        <div class="mb-4 flex flex-wrap items-center gap-3 rounded-xl border border-ink-700 bg-ink-900/50 p-3.5">
          <LoaderBadge loader={selectedLauncherInstance.loader || "vanilla"} size="md" />
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2">
              <h3 class="truncate text-sm font-semibold text-white">{selectedLauncherInstance.name}</h3>
              <span class="badge {selectedLauncherInstance.launcher === 'prism' ? 'bg-violet-400/10 text-violet-300' : 'bg-sky-400/10 text-sky-300'}">{selectedLauncherInstance.launcherName}</span>
            </div>
            <p class="mt-0.5 truncate text-[11.5px] text-slate-500">{loaderName(selectedLauncherInstance.loader)} {selectedLauncherInstance.loaderVersion || ""} · Minecraft {selectedLauncherInstance.mcVersion} · {selectedLauncherInstance.modCount} jar{selectedLauncherInstance.modCount === 1 ? "" : "s"} in mods/</p>
          </div>
          <button class="btn btn-ghost btn-sm" on:click={back}><ArrowLeft size={13} /> Change instance</button>
        </div>
      {/if}

      {#if launcherAnalysisLoading}
        <div class="flex min-h-[360px] flex-col items-center justify-center rounded-2xl border border-ink-700 bg-ink-900/40 px-6 py-10 text-center">
          <div class="relative flex h-16 w-16 items-center justify-center">
            <svg class="absolute inset-0 -rotate-90" viewBox="0 0 64 64">
              <circle cx="32" cy="32" r="27" fill="none" stroke="#1f2835" stroke-width="4" />
              <circle cx="32" cy="32" r="27" fill="none" stroke="#45d87c" stroke-width="4" stroke-linecap="round" stroke-dasharray="169.65" stroke-dashoffset={169.65 * (1 - (launcherScanProgress.percent || 0) / 100)} class="transition-all duration-300" />
            </svg>
            <Laptop size={20} class="text-fable-400" />
          </div>
          <h4 class="mt-4 text-sm font-semibold text-white">{launcherScanProgress.message || "Analyzing launcher instance…"}</h4>
          <p class="mt-1.5 max-w-md text-xs leading-relaxed text-slate-500">Fable hashes every jar in the instance's mods folder, asks Modrinth what each mod is, and removes client-only, duplicate and loader-incompatible files automatically. Large packs with 200+ mods can take a little while.</p>
          <div class="mt-4 w-full max-w-sm">
            <div class="h-1.5 overflow-hidden rounded-full bg-ink-700"><div class="h-full rounded-full bg-fable-500 transition-all duration-300" style="width:{Math.max(3, launcherScanProgress.percent || 0)}%"></div></div>
            <div class="mt-1.5 flex justify-between text-[10.5px] uppercase tracking-wider text-slate-600"><span>{launcherScanProgress.stage || "starting"}</span><span>{Math.round(launcherScanProgress.percent || 0)}%</span></div>
          </div>
        </div>
      {:else if launcherAnalysisError}
        <div class="flex min-h-[300px] flex-col items-center justify-center rounded-2xl border border-red-500/25 bg-red-500/5 px-6 py-10 text-center">
          <XCircle size={30} class="text-red-400" />
          <h4 class="mt-3 text-sm font-semibold text-white">Could not analyze this launcher instance</h4>
          <p class="mx-auto mt-2 max-w-lg break-words text-xs leading-relaxed text-slate-400">{launcherAnalysisError}</p>
          <div class="mt-4 flex flex-wrap justify-center gap-2">
            <button class="btn btn-primary btn-sm" on:click={retryLauncherAnalysis}><RefreshCw size={13} /> Try again</button>
            <button class="btn btn-secondary btn-sm" on:click={back}><ArrowLeft size={13} /> Choose another instance</button>
          </div>
        </div>
      {:else if launcherAnalysis}
        <!-- Summary chips -->
        <div class="mb-3 flex flex-wrap items-center gap-2">
          <span class="chip"><Package size={12} /> {launcherTotalCount} mod{launcherTotalCount === 1 ? "" : "s"} found</span>
          <span class="chip !border-fable-500/25 !bg-fable-500/[0.07] !text-fable-300"><CheckCircle2 size={12} /> {launcherIncludedCount} will be kept</span>
          {#if launcherRemovedNow > 0}<span class="chip !border-red-500/25 !bg-red-500/[0.06] !text-red-300"><XCircle size={12} /> {launcherRemovedNow} will be left out</span>{/if}
          {#if launcherAnalysis.clientOnlyCount > 0}<span class="chip">Client-only: <span class="text-red-300">{launcherAnalysis.clientOnlyCount}</span></span>{/if}
          {#if launcherAnalysis.duplicateCount > 0}<span class="chip">Duplicates: <span class="text-amberx-400">{launcherAnalysis.duplicateCount}</span></span>{/if}
          {#if launcherAnalysis.wrongLoaderCount > 0}<span class="chip">Loader mismatch: <span class="text-orange-300">{launcherAnalysis.wrongLoaderCount}</span></span>{/if}
          {#if launcherAnalysis.unverifiedCount > 0}<span class="chip">Unverified kept: <span class="text-sky-300">{launcherAnalysis.unverifiedCount}</span></span>{/if}
        </div>

        {#if launcherAnalysis.dirsToCopy?.length}
          <div class="mb-3 flex flex-wrap items-center gap-x-2 gap-y-1.5 rounded-xl border border-ink-700/70 bg-ink-900/40 px-3.5 py-2.5 text-[11.5px] text-slate-500">
            <FolderOpen size={13} class="text-slate-400" />
            <span>Also copying from the instance:</span>
            {#each launcherAnalysis.dirsToCopy as d}<span class="rounded bg-ink-800 px-1.5 py-0.5 font-mono text-[10.5px] text-slate-300">{d}/</span>{/each}
            <span class="text-slate-600">· worlds, resource packs, shader packs and options.txt are not copied</span>
          </div>
        {/if}

        {#each launcherAnalysis.warnings || [] as w}
          <div class="mb-2 flex items-start gap-2 rounded-xl border border-amberx-400/20 bg-amberx-400/5 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-amberx-400">
            <AlertTriangle size={14} class="mt-0.5 shrink-0" /><span class="break-words">{w}</span>
          </div>
        {/each}

        <!-- Filters -->
        <div class="mb-3 flex flex-wrap items-center gap-2">
          <div class="inline-flex rounded-lg border border-ink-700 bg-ink-900 p-0.5">
            <button class="rounded-md px-2.5 py-1.5 text-[11.5px] font-medium {launcherFilter === 'all' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => (launcherFilter = "all")}>All ({launcherTotalCount})</button>
            <button class="rounded-md px-2.5 py-1.5 text-[11.5px] font-medium {launcherFilter === 'kept' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => (launcherFilter = "kept")}>Kept ({launcherIncludedCount})</button>
            <button class="rounded-md px-2.5 py-1.5 text-[11.5px] font-medium {launcherFilter === 'removed' ? 'bg-ink-700 text-white' : 'text-slate-400 hover:text-slate-200'}" on:click={() => (launcherFilter = "removed")}>Left out ({launcherRemovedNow})</button>
          </div>
          <div class="relative min-w-[160px] flex-1">
            <Search size={13} class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-slate-500" />
            <input class="input input-sm py-1.5 pl-8" placeholder="Search mods by name, file or reason…" bind:value={launcherReviewQuery} />
          </div>
          {#if launcherManualIncluded > 0 || launcherManualExcluded > 0}
            <span class="text-[11px] font-medium text-amberx-400">{launcherManualIncluded} re-included · {launcherManualExcluded} excluded manually</span>
          {/if}
          <button class="btn btn-ghost btn-sm" on:click={resetLauncherSelection} title="Restore the automatic keep/remove decisions"><RotateCcw size={13} /> Reset auto selection</button>
          {#if launcherTotalCount > 0}<button class="btn btn-ghost btn-sm" on:click={keepAllLauncherMods} title="Keep every jar, including client-only and duplicate mods"><Check size={13} /> Keep all</button>{/if}
        </div>

        {#if launcherReviewMods.length === 0}
          <div class="rounded-xl border border-ink-700 bg-ink-900/40 px-6 py-10 text-center">
            <Package size={22} class="mx-auto mb-2 text-slate-600" />
            <p class="text-sm text-slate-300">{launcherTotalCount === 0 ? "This instance has no mods in its mods folder" : "No mods match this filter"}</p>
            <p class="mt-1 text-xs text-slate-500">{launcherTotalCount === 0 ? "You can still import the instance — Fable will create the server with the instance's loader and copy any config folders." : "Try another filter or clear the search box."}</p>
          </div>
        {:else}
          <div class="card overflow-hidden">
            <div class="max-h-[300px] divide-y divide-ink-700/50 overflow-y-auto">
              {#each launcherReviewMods as m (m.fileName)}
                {@const included = !!launcherIncluded[m.fileName]}
                {@const meta = launcherDecisionMeta(m.decision)}
                <div class="flex items-start gap-3 px-3.5 py-2.5 transition-colors {included ? 'bg-transparent hover:bg-ink-800/40' : 'bg-red-500/[0.025] hover:bg-red-500/[0.05]'}">
                  <button
                    class="relative mt-0.5 inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-transparent transition-colors focus-visible:ring-2 focus-visible:ring-fable-400/60 {included ? 'bg-fable-500' : 'bg-ink-600'}"
                    role="switch"
                    aria-checked={included}
                    aria-label={included ? `Exclude ${m.title}` : `Include ${m.title}`}
                    title={included ? "Included in the server — click to exclude" : "Left out — click to include anyway"}
                    on:click={() => toggleLauncherMod(m)}
                  >
                    <span class="pointer-events-none inline-block h-3.5 w-3.5 rounded-full bg-white shadow transition-transform {included ? 'translate-x-[18px]' : 'translate-x-0.5'}"></span>
                  </button>
                  {#if m.iconUrl}
                    <img src={m.iconUrl} alt="" class="mt-0.5 h-8 w-8 shrink-0 rounded-lg bg-ink-900 object-cover ring-1 ring-ink-700" loading="lazy" />
                  {:else}
                    <div class="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-ink-800 text-slate-500 ring-1 ring-ink-700"><Package size={15} /></div>
                  {/if}
                  <div class="min-w-0 flex-1">
                    <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
                      <span class="truncate text-[13px] font-semibold {included ? 'text-slate-100' : 'text-slate-400'}">{m.title}</span>
                      {#if m.version}<span class="rounded bg-ink-750 px-1.5 py-0.5 font-mono text-[10px] text-slate-400">{m.version}</span>{/if}
                      <span class="badge {meta.cls}">{meta.label}</span>
                      {#if m.remove && included}<span class="badge bg-amberx-400/10 text-amberx-400">Included manually</span>{/if}
                      {#if !m.remove && !included}<span class="badge bg-red-500/10 text-red-300">Excluded manually</span>{/if}
                      {#if !m.remove}<span class="text-[10.5px] font-medium {included ? 'text-fable-400' : 'text-slate-500'}">{included ? "Will be kept" : "Will be left out"}</span>{/if}
                    </div>
                    <p class="mt-0.5 text-[11.5px] leading-relaxed {included ? 'text-slate-500' : 'text-slate-500'}">{m.reason}</p>
                    <div class="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[10.5px] text-slate-600">
                      <span class="max-w-[280px] truncate font-mono text-slate-600" title={m.fileName}>{m.fileName}</span>
                      <span>·</span>
                      <span>{formatBytes(m.size)}</span>
                      <span>·</span>
                      <span>{m.matchedBy === "modrinth" ? "Verified on Modrinth" : m.matchedBy === "filename" ? "Filename heuristic" : "Unverified local jar"}</span>
                      {#if m.serverSide}<span>·</span><span>server side: {m.serverSide}</span>{/if}
                    </div>
                  </div>
                </div>
              {/each}
            </div>
            <div class="flex items-center justify-between border-t border-ink-700/60 bg-ink-900/30 px-3.5 py-2 text-[10.5px] text-slate-600">
              <span>Showing {launcherReviewMods.length} of {launcherTotalCount} mod{launcherTotalCount === 1 ? "" : "s"}</span>
              <span>Toggle any switch to override the automatic decision</span>
            </div>
          </div>
        {/if}
      {/if}
    {/if}

    <!-- STEP: EXISTING SERVER FOLDER -->
    {#if stepId === "existing"}
      <div class="mb-4 inline-flex flex-wrap rounded-lg border border-ink-700 bg-ink-900 p-0.5">
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("software")}>Server software</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("modpack")}>Modrinth modpack</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("import")}>Import .mrpack</button>
        <button class="rounded-md px-3 py-1.5 text-xs font-medium text-slate-400 hover:text-slate-200" on:click={() => switchMode("launcher")}>Launcher instance</button>
        <button class="rounded-md bg-ink-700 px-3 py-1.5 text-xs font-medium text-white" on:click={() => switchMode("existing")}>Existing server</button>
      </div>

      <div class="mb-4 flex flex-wrap items-start justify-between gap-3">
        <div class="max-w-2xl">
          <h3 class="flex items-center gap-2 text-sm font-semibold text-white"><FolderOpen size={15} class="text-fable-400" /> Import an existing Minecraft server</h3>
          <p class="mt-1 text-xs leading-relaxed text-slate-500">Point Fable at a server folder you already run — it contains files like <span class="font-mono text-slate-400">server.jar</span> or <span class="font-mono text-slate-400">run.sh</span>, <span class="font-mono text-slate-400">world/</span>, <span class="font-mono text-slate-400">mods/</span>, <span class="font-mono text-slate-400">plugins/</span> and <span class="font-mono text-slate-400">server.properties</span>. Fable detects the software, version and launch method, then takes the folder over <span class="text-slate-300">without re-downloading or rewriting any server, world, mod or config files</span>.</p>
        </div>
        {#if existingInfo}
          <div class="flex shrink-0 items-center gap-2">
            <button class="btn btn-secondary btn-sm" disabled={existingBusy} on:click={() => inspectExistingFolder(existingScriptOverride, false)}><RefreshCw size={13} class={existingBusy ? "animate-spin" : ""} /> Re-scan</button>
            <button class="btn btn-secondary btn-sm" disabled={existingBusy} on:click={pickExistingFolder}><FolderOpen size={13} /> Choose different folder…</button>
          </div>
        {/if}
      </div>

      {#if existingBusy}
        <div class="flex min-h-[300px] flex-col items-center justify-center rounded-2xl border border-ink-700 bg-ink-900/40 px-6 py-10 text-center">
          <Loader2 size={26} class="animate-spin text-fable-400" />
          <h4 class="mt-3 text-sm font-semibold text-white">Inspecting server folder…</h4>
          <p class="mt-1.5 max-w-md text-xs leading-relaxed text-slate-500">Looking for launch scripts, libraries, server jars, logs and server.properties. Large server folders may take a moment to measure.</p>
        </div>
      {:else if !existingInfo}
        <button
          class="group flex w-full flex-col items-center justify-center rounded-2xl border-2 border-dashed border-ink-600 bg-ink-900/40 px-6 py-10 text-center transition-colors hover:border-fable-500/50 hover:bg-fable-500/[0.03]"
          on:click={pickExistingFolder}
        >
          <div class="mb-3 flex h-12 w-12 items-center justify-center rounded-2xl bg-ink-800 text-slate-400 ring-1 ring-ink-600 transition-colors group-hover:text-fable-400"><FolderOpen size={22} /></div>
          <p class="text-sm font-medium text-slate-200">Choose your existing server folder</p>
          <p class="mt-1 max-w-lg text-xs leading-relaxed text-slate-500">Vanilla, Paper, Purpur, Folia, Fabric, Quilt, Forge, NeoForge and proxies (Velocity, Waterfall, BungeeCord) are detected automatically. You can also drop in a server created by another tool or copied from another machine.</p>
          <span class="btn btn-primary btn-sm mt-4 pointer-events-none"><FolderOpen size={13} /> Browse for server folder…</span>
        </button>
        {#if existingError}
          <div class="mt-3 flex items-start gap-2.5 rounded-xl border border-red-500/25 bg-red-500/5 px-3.5 py-3 text-xs leading-relaxed text-red-300">
            <AlertTriangle size={14} class="mt-0.5 shrink-0" /><span class="break-words">{existingError}</span>
          </div>
        {/if}
        {#if existingPath && !existingError}
          <p class="mt-2 truncate text-center font-mono text-[11px] text-slate-600">Selected: {existingPath}</p>
        {/if}
      {:else}
        {@const info = existingInfo}
        <div class="rounded-2xl border {info.supported ? 'border-ink-700' : 'border-red-500/25'} bg-ink-900/50 p-4">
          <div class="flex items-start gap-3.5">
            <LoaderBadge loader={info.loader || "vanilla"} size="lg" />
            <div class="min-w-0 flex-1">
              <div class="flex flex-wrap items-center gap-2">
                <h3 class="truncate text-base font-semibold text-white">{info.name}</h3>
                {#if info.supported}
                  <span class="badge bg-fable-500/10 text-fable-400"><CheckCircle2 size={11} /> Ready to import</span>
                {:else}
                  <span class="badge bg-red-500/10 text-red-300"><XCircle size={11} /> Not importable</span>
                {/if}
              </div>
              <div class="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-slate-400">
                <span>{info.loader ? loaderName(info.loader) : "Unknown software"}{#if info.loaderVersion} <span class="font-mono text-slate-500">{info.loaderVersion}</span>{/if}</span>
                <span class="text-slate-700">•</span>
                <span>Minecraft <span class="text-slate-200">{info.mcVersion}</span></span>
                <span class="text-slate-700">•</span>
                <span>Port <span class="font-mono text-slate-200">{info.port}</span></span>
              </div>
              <p class="mt-1.5 truncate font-mono text-[10.5px] text-slate-600" title={info.path}>{info.path}</p>
            </div>
          </div>

          {#if existingError}
            <div class="mt-3 flex items-start gap-2.5 rounded-xl border border-red-500/25 bg-red-500/5 px-3.5 py-3 text-xs leading-relaxed text-red-300">
              <AlertTriangle size={15} class="mt-0.5 shrink-0" /><span class="break-words">{existingError}</span>
            </div>
          {/if}

          {#if !info.supported}
            <div class="mt-3 flex items-start gap-2.5 rounded-xl border border-red-500/25 bg-red-500/5 px-3.5 py-3 text-xs leading-relaxed text-red-300">
              <AlertTriangle size={15} class="mt-0.5 shrink-0" /><span>{info.issue || "This folder cannot be imported as a server."}</span>
            </div>
            <div class="mt-3 rounded-xl border border-ink-700 bg-ink-900/60 p-3.5">
              <div class="flex items-start gap-2.5">
                <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-ink-800 text-slate-400 ring-1 ring-ink-700"><FileArchive size={15} /></div>
                <div class="min-w-0 flex-1">
                  <div class="text-xs font-semibold text-slate-100">Start your server through a different script?</div>
                  <p class="mt-1 text-[11.5px] leading-relaxed text-slate-500">If this folder has a custom startup script (for example <span class="font-mono text-slate-400">launch.sh</span>, <span class="font-mono text-slate-400">start-server.sh</span> or a custom <span class="font-mono text-slate-400">.bat</span>), select it here and Fable will launch the server through that script instead of a JAR.</p>
                  <div class="mt-3 flex flex-wrap items-center gap-1.5">
                    {#each info.startupScripts || [] as script}
                      <button class="chip !border-amberx-400/30 !bg-amberx-400/10 !py-1.5 !px-2.5 !text-amberx-400 transition-colors hover:!border-amberx-400/60 hover:!bg-amberx-400/20" disabled={existingBusy} on:click={() => useExistingScript(script)} title="Launch the server with {script}">
                        <FileArchive size={12} /> {script}
                      </button>
                    {/each}
                    <button class="btn btn-primary btn-sm" disabled={existingBusy} on:click={chooseExistingScript}>
                      {#if existingBusy}<Loader2 size={13} class="animate-spin" />{:else}<FolderOpen size={13} />{/if} Select startup script…
                    </button>
                    {#if existingScriptOverride}
                      <button class="btn btn-ghost btn-sm" disabled={existingBusy} on:click={clearExistingScriptOverride}><RotateCcw size={13} /> Use auto-detect</button>
                    {/if}
                  </div>
                  {#if !(info.startupScripts || []).length}
                    <p class="mt-2 text-[11px] text-slate-600">No <span class="font-mono">.sh</span>/<span class="font-mono">.bat</span>/<span class="font-mono">.cmd</span> script files were found in the server root — use <span class="text-slate-400">Select startup script…</span> to browse inside subfolders.</p>
                  {/if}
                </div>
              </div>
            </div>
          {:else}
            <div class="mt-4 grid grid-cols-2 gap-2.5 sm:grid-cols-4">
              <div class="rounded-lg border border-ink-700/70 bg-ink-850/70 px-3 py-2">
                <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">Launch method</div>
                <div class="mt-0.5 truncate font-mono text-[11.5px] text-slate-200" title={info.jarFile}>{info.launchKind === "run_script" ? `Script · ${info.jarFile}` : `JAR · ${info.jarFile}`}</div>
              </div>
              <div class="rounded-lg border border-ink-700/70 bg-ink-850/70 px-3 py-2">
                <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">Content</div>
                <div class="mt-0.5 text-[11.5px] text-slate-200">{info.modsCount} mod{info.modsCount === 1 ? "" : "s"} · {info.pluginsCount} plugin{info.pluginsCount === 1 ? "" : "s"}</div>
              </div>
              <div class="rounded-lg border border-ink-700/70 bg-ink-850/70 px-3 py-2">
                <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">Server size</div>
                <div class="mt-0.5 text-[11.5px] text-slate-200">{formatImportBytes(info.totalSizeBytes)}</div>
              </div>
              <div class="rounded-lg border border-ink-700/70 bg-ink-850/70 px-3 py-2">
                <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">EULA</div>
                <div class="mt-0.5 text-[11.5px] {info.eulaAccepted ? 'text-fable-400' : 'text-amberx-400'}">{info.eulaAccepted ? "Already accepted" : "Not accepted yet"}</div>
              </div>
              <div class="rounded-lg border border-ink-700/70 bg-ink-850/70 px-3 py-2">
                <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">MOTD</div>
                <div class="mt-0.5 truncate text-[11.5px] text-slate-200" title={info.motd || ""}>{info.motd || "—"}</div>
              </div>
              <div class="rounded-lg border border-ink-700/70 bg-ink-850/70 px-3 py-2">
                <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">Players / world</div>
                <div class="mt-0.5 truncate text-[11.5px] text-slate-200">{info.maxPlayers ?? "—"} max · {info.levelName || "world"}</div>
              </div>
              <div class="col-span-2 rounded-lg border border-ink-700/70 bg-ink-850/70 px-3 py-2">
                <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">Worlds found</div>
                <div class="mt-0.5 flex flex-wrap gap-1.5">
                  {#if info.worlds?.length}
                    {#each info.worlds as w}<span class="rounded bg-ink-800 px-1.5 py-0.5 font-mono text-[10.5px] text-slate-300">{w}</span>{/each}
                  {:else}
                    <span class="text-[11.5px] text-slate-500">No world folders yet — the server will create one on first start</span>
                  {/if}
                </div>
              </div>
            </div>

            <div class="mt-3 flex flex-wrap items-center gap-2 rounded-lg border border-ink-700/70 bg-ink-850/60 px-3.5 py-2.5">
              <span class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">Startup</span>
              {#if info.launchKind === "run_script"}
                <span class="font-mono text-[11.5px] text-slate-200">{info.jarFile}</span>
                {#if existingScriptOverride}<span class="badge bg-amberx-400/10 text-amberx-400">Custom script</span>{:else}<span class="badge bg-fable-500/10 text-fable-400">Auto-detected</span>{/if}
              {:else}
                <span class="text-[11.5px] text-slate-400">Launched directly as <span class="font-mono text-slate-300">{info.jarFile}</span></span>
              {/if}
              <div class="ml-auto flex flex-wrap items-center gap-1.5">
                {#if info.launchKind !== "run_script"}
                  {#each (info.startupScripts || []).slice(0, 2) as script}
                    <button class="chip !py-1.5 transition-colors hover:!border-amberx-400/40 hover:!text-amberx-400" disabled={existingBusy} on:click={() => useExistingScript(script)} title="Launch the server with {script}">
                      <FileArchive size={11} /> Use {script}
                    </button>
                  {/each}
                {/if}
                <button class="btn btn-secondary btn-sm" disabled={existingBusy} on:click={chooseExistingScript}>
                  {#if existingBusy}<Loader2 size={13} class="animate-spin" />{:else}<FolderOpen size={13} />{/if} {info.launchKind === "run_script" ? "Use different script…" : "Use startup script…"}
                </button>
                {#if existingScriptOverride}
                  <button class="btn btn-ghost btn-sm" disabled={existingBusy} on:click={clearExistingScriptOverride} title="Go back to the auto-detected launch method"><RotateCcw size={13} /> Auto</button>
                {/if}
              </div>
            </div>

            <div class="mt-3 rounded-lg border border-ink-700/60 bg-ink-900/40 px-3.5 py-2.5">
              <div class="text-[10px] font-semibold uppercase tracking-wider text-slate-600">Why Fable thinks this is {loaderName(info.loader)} {info.mcVersion}</div>
              <ul class="mt-1.5 space-y-1 text-[11.5px] leading-relaxed text-slate-400">
                {#each info.evidence as line}
                  <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span><span class="break-words">{line}</span></li>
                {/each}
              </ul>
            </div>

            {#each info.warnings || [] as w}
              <div class="mt-2.5 flex items-start gap-2 rounded-xl border border-amberx-400/20 bg-amberx-400/5 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-amberx-400">
                <AlertTriangle size={14} class="mt-0.5 shrink-0" /><span class="break-words">{w}</span>
              </div>
            {/each}

            <div class="mt-3 flex items-start gap-2 rounded-xl border border-sky-400/15 bg-sky-400/[0.04] px-3.5 py-2.5 text-[11.5px] leading-relaxed text-sky-200/90">
              <Info size={14} class="mt-0.5 shrink-0 text-sky-300" />
              <span>Nothing has been modified. On the next step you choose whether Fable should <span class="font-medium text-white">move</span> this folder into its managed server directory (recommended) or <span class="font-medium text-white">copy</span> it and leave the original untouched. If the existing server is running, stop it first.</span>
            </div>
          {/if}
        </div>
      {/if}
    {/if}

    <!-- STEP: CONFIGURE -->
    {#if stepId === "configure"}
      <div class="grid gap-5 lg:grid-cols-[1.2fr_0.8fr]">
        <div class="space-y-4">
          {#if mode === "existing"}
            <div class="rounded-xl border border-ink-700 bg-ink-900/50 p-4">
              <div class="mb-3 flex items-center gap-2 text-sm font-semibold text-slate-100"><FolderOpen size={15} class="text-fable-400" /> How should the existing folder be imported?</div>
              <div class="grid gap-2 sm:grid-cols-2">
                <button type="button" class="flex items-start gap-3 rounded-xl border p-3 text-left transition-colors {importMode === 'move' ? 'border-fable-500/50 bg-fable-500/[0.06]' : 'border-ink-700 bg-ink-900/40 hover:border-ink-500'}" on:click={() => (importMode = "move")}>
                  <span class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border {importMode === 'move' ? 'border-fable-400 bg-fable-500' : 'border-ink-500'}">{#if importMode === "move"}<span class="h-1.5 w-1.5 rounded-full bg-ink-950"></span>{/if}</span>
                  <span class="min-w-0">
                    <span class="block text-xs font-semibold text-slate-100">Move into Fable <span class="ml-1 rounded bg-fable-500/10 px-1.5 py-0.5 text-[9.5px] font-bold uppercase tracking-wide text-fable-400">Recommended</span></span>
                    <span class="mt-1 block text-[11px] leading-relaxed text-slate-500">Moves the folder into Fable's managed server directory instantly. No extra disk space is used; the original path stops existing.</span>
                  </span>
                </button>
                <button type="button" class="flex items-start gap-3 rounded-xl border p-3 text-left transition-colors {importMode === 'copy' ? 'border-fable-500/50 bg-fable-500/[0.06]' : 'border-ink-700 bg-ink-900/40 hover:border-ink-500'}" on:click={() => (importMode = "copy")}>
                  <span class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border {importMode === 'copy' ? 'border-fable-400 bg-fable-500' : 'border-ink-500'}">{#if importMode === "copy"}<span class="h-1.5 w-1.5 rounded-full bg-ink-950"></span>{/if}</span>
                  <span class="min-w-0">
                    <span class="block text-xs font-semibold text-slate-100">Copy folder</span>
                    <span class="mt-1 block text-[11px] leading-relaxed text-slate-500">Copies every file into Fable's server directory and leaves the original folder untouched. Uses extra disk space equal to the server size ({formatImportBytes(existingInfo?.totalSizeBytes || 0)}).</span>
                  </span>
                </button>
              </div>
              <p class="mt-2 text-[11px] leading-relaxed text-slate-600">In both cases Fable becomes the manager of the imported server. Worlds, mods, plugins, configs and launch files are preserved as-is — only the chosen port in <span class="font-mono text-slate-500">server.properties</span> and <span class="font-mono text-slate-500">eula.txt</span> are checked.</p>
            </div>
          {/if}
          <div class="grid gap-4 sm:grid-cols-[1fr_150px]">
            <div>
              <label class="label" for="wiz-name">Server name</label>
              <input id="wiz-name" class="input" bind:value={name} maxlength="60" placeholder="My Minecraft Server" />
              {#if !nameValid}<p class="mt-1 text-[11px] text-red-400">Give your server a name (1–60 characters).</p>{/if}
            </div>
            <div>
              <label class="label" for="wiz-port">Port</label>
              <input id="wiz-port" class="input" type="number" min="1" max="65535" bind:value={port} />
              {#if !portValid}<p class="mt-1 text-[11px] text-red-400">Use a port from 1–65535.</p>{:else if mode === "existing" && existingInfo && Number(existingInfo.port) !== Number(port)}<p class="mt-1 text-[10.5px] leading-snug text-amberx-400">server.properties will be updated from port {existingInfo.port} to {port}.</p>{:else if mode === "existing"}<p class="mt-1 text-[10.5px] text-slate-600">Detected from server.properties.</p>{/if}
            </div>
          </div>

          <div class="rounded-xl border border-ink-700 bg-ink-900/50 p-4">
            <div class="mb-3 flex items-center justify-between">
              <div class="flex items-center gap-2 text-sm font-semibold text-slate-100"><Cpu size={15} class="text-fable-400" /> Memory allocation</div>
              <span class="rounded-md bg-ink-750 px-2 py-0.5 font-mono text-xs text-fable-300">{memMaxGb} GB</span>
            </div>
            <input
              type="range"
              min="256"
              max={Math.max(1024, maxAlloc)}
              step="256"
              value={memMax}
              on:input={(e) => applyMemorySlider(e.currentTarget.value)}
              class="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-ink-600 accent-fable-500"
              aria-label="Maximum memory"
            />
            <div class="mt-1.5 flex justify-between text-[11px] text-slate-600">
              <span>256 MB</span>
              <span>{totalMem ? `Up to ${(maxAlloc / 1024).toFixed(1)} GB available on this PC` : "System memory unknown"}</span>
            </div>
            <div class="mt-3 grid grid-cols-2 gap-3">
              <div>
                <label class="label" for="wiz-memmin">Initial memory (MB)</label>
                <input id="wiz-memmin" class="input input-sm" type="number" min="0" max={memMax} step="256" bind:value={memMin} />
                <p class="mt-1 text-[10.5px] text-slate-600">Use 0 to match maximum.</p>
              </div>
              <div>
                <label class="label" for="wiz-memmax">Maximum memory (MB)</label>
                <input id="wiz-memmax" class="input input-sm" type="number" min="256" max={maxAlloc} step="256" bind:value={memMax} />
                <p class="mt-1 text-[10.5px] text-slate-600">More RAM = more players, mobs & mods.</p>
              </div>
            </div>
            {#if !memValid}<p class="mt-2 text-[11px] text-red-400">Maximum memory must be at least 256 MB and initial memory cannot exceed it.</p>{/if}
          </div>

          <div class="rounded-xl border border-ink-700 bg-ink-900/50 p-4">
            <div class="mb-3 flex items-center justify-between">
              <div class="flex items-center gap-2 text-sm font-semibold text-slate-100"><Sparkles size={15} class="text-fable-400" /> Java runtime</div>
              {#if requiredJava}<span class="badge bg-ink-750 text-slate-400">Needs Java {requiredJava}+</span>{/if}
            </div>
            {#if javas.length}
              <select class="select" value={javaCustom ? "__custom__" : javaPath} on:change={(e) => selectJavaPreset(e.currentTarget.value)}>
                {#each javas as j (j.path)}
                  <option value={j.path}>{javaLabel(j)}{requiredJava && j.major >= requiredJava ? " · recommended" : ""}</option>
                {/each}
                {#if customJavaPath && javas.some((j) => j.path === customJavaPath)}
                  <option value={customJavaPath}>{customJavaPath}{customJavaInfo ? ` (Java ${customJavaInfo.major})` : ""}</option>
                {/if}
                <option value="__custom__">Custom Java path…</option>
              </select>
            {:else}
              <p class="mb-2 text-xs text-amberx-400">No Java runtime was found automatically. Enter the path to your Java executable.</p>
            {/if}
            {#if javaCustom || javas.length === 0}
              <div class="mt-2 flex gap-2">
                <input class="input input-sm flex-1 font-mono text-[12px]" placeholder={$meta?.os === "windows" ? "C:\\Program Files\\Java\\jdk-21\\bin\\java.exe" : "/usr/lib/jvm/java-21/bin/java"} bind:value={customJavaPath} on:input={() => { customJavaInfo = null; customJavaError = ""; }} />
                <button class="btn btn-secondary btn-sm" disabled={!customJavaPath.trim() || javaTesting} on:click={testCustomJava}>
                  {#if javaTesting}<Loader2 size={13} class="animate-spin" />{:else}Test{/if}
                </button>
              </div>
              {#if customJavaError}<p class="mt-1.5 break-words text-[11px] text-red-400">{customJavaError}</p>{/if}
              {#if customJavaInfo}<p class="mt-1.5 text-[11px] text-fable-400">Detected {javaLabel(customJavaInfo)}</p>{/if}
            {/if}
            {#if javaTooOld}
              <div class="mt-2 flex items-start gap-2 rounded-lg border border-red-500/20 bg-red-500/5 px-2.5 py-2 text-[11.5px] text-red-300">
                <AlertTriangle size={14} class="mt-0.5 shrink-0" /> The selected Java {chosenJava.major} is older than the required Java {requiredJava}. The server will not start until you choose a newer Java.
              </div>
            {:else if requiredJava && chosenJava}
              <p class="mt-2 text-[11px] text-slate-500">Java {chosenJava.major} satisfies the requirement for this version.</p>
            {/if}
          </div>

          <details class="group rounded-xl border border-ink-700 bg-ink-900/50" open={showAdvanced} on:toggle={(e) => (showAdvanced = e.currentTarget.open)}>
            <summary class="flex cursor-pointer list-none items-center justify-between px-4 py-3 text-sm font-semibold text-slate-200">
              <span class="flex items-center gap-2"><Cpu size={15} class="text-slate-500" /> Advanced JVM options</span>
              <ChevronDown size={15} class="text-slate-500 transition-transform group-open:rotate-180" />
            </summary>
            <div class="border-t border-ink-700/70 p-4">
              <label class="label" for="wiz-jvm">Extra JVM arguments</label>
              <textarea id="wiz-jvm" class="input min-h-[72px] resize-y font-mono text-[12px] leading-relaxed" placeholder="-XX:+UseG1GC …" bind:value={jvmArgs} spellcheck="false"></textarea>
              <p class="hint mt-1.5">Applied before <code class="font-mono text-slate-400">-jar</code>. Leave empty to use Java defaults.</p>
              <div class="mt-3 flex flex-wrap gap-2">
                {#each JAVA_FLAG_PRESETS as preset}
                  <button class="chip transition-colors hover:border-fable-500/40 hover:text-fable-300" on:click={() => applyPreset(preset)} title={preset.description}>+ {preset.name}</button>
                {/each}
                {#if jvmArgs.trim()}<button class="chip text-red-300 hover:border-red-500/40" on:click={() => (jvmArgs = "")}>Clear flags</button>{/if}
              </div>
            </div>
          </details>

          <label class="flex cursor-pointer items-start gap-3 rounded-xl border border-ink-700 bg-ink-900/50 p-3.5">
            <input type="checkbox" class="mt-0.5 h-4 w-4 rounded border-ink-500 bg-ink-900" bind:checked={eula} />
            <span class="text-xs leading-relaxed text-slate-400">
              I agree to the <button type="button" class="link" on:click={() => openExternal("https://aka.ms/MinecraftEULA")}>Minecraft End User License Agreement</button> and confirm that I have the rights to run this server.
            </span>
          </label>
        </div>

        <!-- Summary side -->
        <div class="space-y-3">
          <div class="rounded-xl border border-ink-700 bg-ink-900/60 p-4">
            <h3 class="mb-3 text-[11px] font-semibold uppercase tracking-wider text-slate-500">Summary</h3>
            <div class="flex items-start gap-3">
              <LoaderBadge loader={effectiveLoader || "vanilla"} size="lg" />
              <div class="min-w-0">
                <p class="truncate text-sm font-semibold text-white">{name.trim() || "Unnamed server"}</p>
                <p class="mt-0.5 text-xs text-slate-500">{loaderName(effectiveLoader)} {effectiveLoaderVersion || ""}</p>
                <p class="text-xs text-slate-500">Minecraft {effectiveMc || "—"}</p>
              </div>
            </div>
            {#if mode === "modpack" && selectedPack}
              <div class="mt-3 flex items-start gap-2.5 rounded-lg border border-ink-700 bg-ink-850 p-2.5">
                {#if selectedPack.iconUrl}<img src={selectedPack.iconUrl} alt="" class="h-8 w-8 rounded-lg object-cover" />{/if}
                <div class="min-w-0">
                  <p class="text-[11px] uppercase tracking-wide text-slate-500">Modpack</p>
                  <p class="truncate text-xs font-medium text-slate-200">{selectedPack.title}</p>
                  <p class="truncate text-[11px] text-slate-500">{selectedPackVersion?.versionNumber}</p>
                </div>
              </div>
            {/if}
            {#if mode === "import" && importInfo}
              <div class="mt-3 rounded-lg border border-ink-700 bg-ink-850 p-2.5">
                <p class="text-[11px] uppercase tracking-wide text-slate-500">Imported modpack</p>
                <p class="truncate text-xs font-medium text-slate-200">{importInfo.name} · {importInfo.versionId}</p>
              </div>
            {/if}
            {#if mode === "existing" && existingInfo}
              <div class="mt-3 rounded-lg border border-ink-700 bg-ink-850 p-2.5">
                <div class="flex items-center justify-between gap-2">
                  <p class="text-[11px] uppercase tracking-wide text-slate-500">Existing server</p>
                  <span class="badge {importMode === 'copy' ? 'bg-sky-400/10 text-sky-300' : 'bg-fable-500/10 text-fable-400'}">{importMode === 'copy' ? "Copy" : "Move"}</span>
                </div>
                <p class="mt-1 truncate text-xs font-medium text-slate-200">{existingInfo.name}</p>
                <p class="mt-0.5 text-[11px] text-slate-500">{existingInfo.modsCount} mod{existingInfo.modsCount === 1 ? "" : "s"} · {existingInfo.pluginsCount} plugin{existingInfo.pluginsCount === 1 ? "" : "s"} · {existingInfo.worlds?.length || 0} world folder{existingInfo.worlds?.length === 1 ? "" : "s"}</p>
                <p class="mt-1 truncate font-mono text-[10px] text-slate-600" title={existingInfo.path}>{existingInfo.path}</p>
              </div>
            {/if}
            {#if mode === "launcher" && launcherAnalysis}
              <div class="mt-3 rounded-lg border border-ink-700 bg-ink-850 p-2.5">
                <div class="flex items-center justify-between gap-2">
                  <p class="text-[11px] uppercase tracking-wide text-slate-500">Launcher instance</p>
                  <span class="badge {launcherAnalysis.instance.launcher === 'prism' ? 'bg-violet-400/10 text-violet-300' : 'bg-sky-400/10 text-sky-300'}">{launcherAnalysis.instance.launcherName}</span>
                </div>
                <p class="mt-1 truncate text-xs font-medium text-slate-200">{launcherAnalysis.instance.name}</p>
                <p class="mt-0.5 text-[11px] text-slate-500">{launcherIncludedCount} mod{launcherIncludedCount === 1 ? "" : "s"} kept · {launcherRemovedNow} left out · {launcherAnalysis.dirsToCopy?.length || 0} config folder{launcherAnalysis.dirsToCopy?.length === 1 ? "" : "s"}</p>
              </div>
            {/if}
            <div class="mt-4 space-y-2 text-xs">
              <div class="flex items-center justify-between"><span class="text-slate-500">Address</span><span class="font-mono text-slate-300">{$meta?.localIp || "127.0.0.1"}:{port}</span></div>
              <div class="flex items-center justify-between"><span class="text-slate-500">Memory</span><span class="text-slate-300">{memMin || memMax}–{memMax} MB</span></div>
              <div class="flex items-center justify-between"><span class="text-slate-500">Java</span><span class="max-w-[160px] truncate text-slate-300">{chosenJava ? `Java ${chosenJava.major} · ${chosenJava.vendor}` : effectiveJavaPath || "Not set"}</span></div>
              <div class="flex items-center justify-between"><span class="text-slate-500">Server ID</span><span class="max-w-[140px] truncate font-mono text-[10.5px] text-slate-500">generated on install</span></div>
            </div>
          </div>
          <div class="rounded-xl border border-ink-700/70 bg-ink-900/30 p-4">
            <h3 class="mb-2 flex items-center gap-1.5 text-xs font-semibold text-slate-300"><Info size={13} class="text-slate-500" /> What happens next</h3>
            <ul class="space-y-2 text-[11.5px] leading-relaxed text-slate-500">
              {#if mode === "existing"}
                <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> Your existing folder is {importMode === "copy" ? "copied" : "moved"} into Fable's managed server directory. No server jar, loader, world, mod or config file is downloaded or rewritten.</li>
                <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> Detected software ({loaderName(effectiveLoader)} {effectiveLoaderVersion || ""}, Minecraft {effectiveMc}), launch method, port and memory settings are registered in SQLite.</li>
                <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> <span><code class="font-mono text-slate-400">eula.txt</code> is set to accepted and the port in <code class="font-mono text-slate-400">server.properties</code> is checked; all other properties stay exactly as they are.</span></li>
              {:else}
                <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> The official server jar and loader are downloaded into a dedicated folder.</li>
                {#if mode === "launcher"}
                  <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> {launcherIncludedCount} compatible mod{launcherIncludedCount === 1 ? "" : "s"} and {launcherAnalysis?.dirsToCopy?.length || 0} config folder{launcherAnalysis?.dirsToCopy?.length === 1 ? "" : "s"} are copied from your launcher instance. Client-only, duplicate and loader-incompatible mods stay behind.</li>
                {:else if mode !== "software"}
                  <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> Server-side modpack files are downloaded, verified and overrides applied.</li>
                {/if}
                <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> <span><code class="font-mono text-slate-400">eula.txt</code> and a tuned <code class="font-mono text-slate-400">server.properties</code> are written for you.</span></li>
              {/if}
              <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span> The server is ready — start it, watch the console, and invite your friends.</li>
            </ul>
          </div>
        </div>
      </div>
    {/if}

    <!-- STEP: INSTALL -->
    {#if stepId === "install"}
      <div class="flex min-h-[440px] flex-col items-center justify-center py-4">
        {#if createdServer}
          <div class="flex h-16 w-16 items-center justify-center rounded-3xl bg-fable-500/10 text-fable-400 ring-1 ring-fable-500/30">
            <CheckCircle2 size={34} />
          </div>
          <h3 class="mt-4 text-lg font-semibold text-white">{createdServer.name} is ready!</h3>
          <p class="mt-1.5 max-w-md text-center text-sm text-slate-400">
            {#if mode === "existing"}
              Your existing {loaderName(createdServer.loader)} {createdServer.mcVersion} server folder was imported{importMode === "copy" ? " (the original folder is still untouched)" : ""}. Start it from the server page when you're ready.
            {:else}
              {loaderName(createdServer.loader)} {createdServer.mcVersion} was installed{createdServer.modpack ? `${createdServer.modpack.versionId?.startsWith("launcher:") ? " from " : " with "}${createdServer.modpack.title}` : ""}. Start it from the server page when you're ready.
            {/if}
          </p>
          <div class="mt-5 flex flex-wrap justify-center gap-2">
            <button class="btn btn-primary btn-lg" on:click={openCreated}><Rocket size={16} /> Open server</button>
            <button class="btn btn-secondary btn-lg" on:click={createAnother}>Create another</button>
          </div>
          <div class="mt-5 flex flex-wrap items-center justify-center gap-2 text-xs text-slate-500">
            <span class="chip"><Globe size={12} /> {$meta?.localIp || "127.0.0.1"}:{createdServer.port}</span>
            <span class="chip">Java {createdServer.javaMajor || "?"}</span>
            <span class="chip">{createdServer.memoryMinMb}–{createdServer.memoryMaxMb} MB</span>
            {#if createdServer.modpack}<span class="chip">{createdServer.modpack.title}</span>{/if}
          </div>
        {:else if error}
          <div class="flex h-16 w-16 items-center justify-center rounded-3xl bg-red-500/10 text-red-400 ring-1 ring-red-500/30">
            <XCircle size={34} />
          </div>
          <h3 class="mt-4 text-lg font-semibold text-white">Installation failed</h3>
          <p class="mt-1.5 max-w-lg text-center text-sm text-slate-400">The server could not be created. Nothing was left behind — you can adjust your settings and try again.</p>
          <pre class="code-block mt-4 max-h-[180px] w-full max-w-xl overflow-auto whitespace-pre-wrap break-words p-3.5 text-[11.5px] leading-relaxed text-red-200">{error}</pre>
          <div class="mt-5 flex flex-wrap justify-center gap-2">
            <button class="btn btn-secondary" on:click={back}><ArrowLeft size={15} /> Back to settings</button>
            <button class="btn btn-primary" on:click={startInstall}><RefreshCw size={15} /> Try again</button>
          </div>
        {:else}
          <div class="relative flex h-20 w-20 items-center justify-center">
            <svg class="absolute inset-0 -rotate-90" viewBox="0 0 80 80">
              <circle cx="40" cy="40" r="35" fill="none" stroke="#1f2835" stroke-width="5" />
              <circle cx="40" cy="40" r="35" fill="none" stroke="#45d87c" stroke-width="5" stroke-linecap="round" stroke-dasharray="219.9" stroke-dashoffset={219.9 * (1 - (progress.percent || 0) / 100)} class="transition-all duration-300" />
            </svg>
            <span class="text-sm font-bold text-white">{Math.round(progress.percent || 0)}%</span>
          </div>
          <h3 class="mt-4 text-lg font-semibold text-white">{progress.message || "Preparing installation…"}</h3>
          <p class="mt-1.5 flex items-center gap-2 text-xs text-slate-500">
            {#if progress.indeterminate}<Loader2 size={13} class="animate-spin text-fable-400" />{/if}
            {#if progress.stage === "installer"}This can take several minutes for Forge and NeoForge while libraries are downloaded. Keep Fable open.
            {:else if progress.stage === "modpack"}Downloading and verifying modpack files…
            {:else if progress.stage === "launcher"}Copying server-compatible mods and config folders from {selectedLauncherInstance?.launcherName || "your launcher"}…
            {:else if progress.stage === "import"}Moving or copying your existing server files — worlds, mods, plugins and configs are preserved exactly.
            {:else if progress.stage === "finalize" && mode === "existing"}Updating server.properties port and eula.txt, then registering the server in SQLite.
            {:else}Setting up {loaderName(effectiveLoader)} {effectiveMc}…{/if}
          </p>
          <div class="mt-6 w-full max-w-md">
            <div class="h-1.5 overflow-hidden rounded-full bg-ink-700">
              <div class="h-full rounded-full bg-fable-500 transition-all duration-300 {progress.indeterminate ? 'animate-pulse' : ''}" style="width:{Math.max(3, progress.percent || 0)}%"></div>
            </div>
            <div class="mt-2 flex justify-between text-[10.5px] uppercase tracking-wider text-slate-600">
              <span>{progress.stage || "prepare"}</span>
              <span>{name}</span>
            </div>
          </div>
          <div class="mt-6 rounded-xl border border-ink-700/70 bg-ink-900/40 px-4 py-2.5 text-[11.5px] text-slate-500">
            <span class="text-slate-400">Tip:</span> {#if mode === "existing"}Your imported mods and plugins appear in the Content tab as local files. Use “Check updates” there to identify them on Modrinth and track future updates.{:else}You can install mods, plugins, data packs and resource packs from the Content tab once the server is created.{/if}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  <svelte:fragment slot="footer">
    <div class="flex w-full items-center justify-between gap-3">
      <div class="text-xs text-slate-500">
        {#if stepId === "software"}Selected: <span class="font-medium text-slate-300">{loaderName(selectedLoader)}</span>
        {:else if stepId === "version"}<span class="font-medium text-slate-300">{loaderName(selectedLoader)} {mcVersion}</span>
        {:else if stepId === "configure"}{#if mode === "launcher"}Only the mods marked “kept” and the listed config folders are copied from your instance.{:else if mode === "existing"}The folder is only {importMode === "copy" ? "copied" : "moved"} when you click Import server. Nothing is changed before that.{:else}Everything is downloaded only when you click Create &amp; install.{/if}
        {:else if stepId === "modpack"}Pick a modpack to continue
        {:else if stepId === "packVersion"}Selected version will be installed on the server
        {:else if stepId === "import"}Only server-side files from the pack are installed
        {:else if stepId === "launcher"}Pick a Prism Launcher or ATLauncher instance to analyze
        {:else if stepId === "modReview"}Client-only, duplicate and loader-incompatible mods are removed automatically — review or override before continuing
        {:else if stepId === "existing"}
          {#if existingInfo && existingInfo.supported}Check the detected software and folder details, then continue to configure.
          {:else if existingInfo && (existingInfo.startupScripts || []).length}No launch script detected — select a startup script below to continue.
          {:else if existingInfo}Fix the issue above or choose a different server folder.
          {:else}Pick the folder of an existing Minecraft server to inspect it.{/if}
        {/if}
      </div>
      <div class="flex items-center gap-2">
        {#if stepIndex > 0}
          <button class="btn btn-secondary" on:click={back}><ArrowLeft size={15} /> Back</button>
        {/if}
        {#if stepId === "configure"}
          <button class="btn btn-primary btn-lg" disabled={!canNext} on:click={next}>
            {#if mode === "existing"}<FolderOpen size={16} /> Import server{:else}<Rocket size={16} /> Create &amp; install{/if}
          </button>
        {:else}
          <button class="btn btn-primary" disabled={!canNext} on:click={next}>Next <ArrowRight size={15} /></button>
        {/if}
      </div>
    </div>
  </svelte:fragment>
</Modal>
