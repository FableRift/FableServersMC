<script>
  import { onMount } from "svelte";
  import {
    Cloud, CloudUpload, CloudDownload, RefreshCw, Copy, Check, Loader2, Lock, Trash2, LogOut,
    KeyRound, Users, AlertTriangle, CheckCircle2, ArrowRight, FolderOpen, Gamepad2, RotateCw,
    XCircle, Link2, Unlink, ShieldAlert, Info, Monitor, Download, Upload, Clock, WifiOff,
    Plus, Server as ServerIcon,
  } from "lucide-svelte";
  import {
    servers, meta, toast, askConfirm, navigate, formatBytes, formatDate, refreshServers,
  } from "../lib/stores.js";
  import {
    cloudOverview, cloudWorkspace, cloudProgress, refreshCloud, refreshWorkspace, bindCloudEvents, clearProgress,
  } from "../lib/cloudStore.js";
  import { api, copyText, pickDirectory, openExternal } from "../lib/api.js";
  import { loaderName } from "../lib/loaders.js";
  import LoaderBadge from "../lib/components/LoaderBadge.svelte";

  let mode = "create";
  let apiUrl = "";
  let workspaceName = "";
  let deviceName = "My PC";
  let inviteCode = "";
  let busy = "";
  let error = "";
  let copiedKey = "";
  let copyTimer = null;
  let savesDirs = [];
  let checkoutServerId = null;
  let selectedSaves = "";

  try {
    apiUrl = localStorage.getItem("fable.cloudApiUrl") || "";
  } catch {
    apiUrl = "";
  }

  $: account = $cloudOverview.account;
  $: links = $cloudOverview.links || [];
  $: remoteServers = $cloudOverview.servers || [];
  $: localServers = $servers || [];
  $: linkByCloud = Object.fromEntries(links.map((l) => [l.cloudServerId, l]));
  $: linkedLocalIds = new Set(links.map((l) => l.serverId));
  $: unlinkedLocal = localServers.filter((s) => !linkedLocalIds.has(s.id));
  $: devices = $cloudWorkspace?.devices || [];
  $: isAdmin = $cloudWorkspace?.device?.role === "admin";
  $: progressList = Object.entries($cloudProgress).map(([key, p]) => ({ key, ...p }));

  onMount(() => {
    if (account && $meta?.os) deviceName = $meta.os === "windows" ? "Windows PC" : $meta.os === "macos" ? "Mac" : "Linux PC";
    bindCloudEvents();
    loadSaves();
  });

  async function loadSaves() {
    try {
      savesDirs = await api.cloudDetectSavesDirs();
      if (!selectedSaves && savesDirs.length) selectedSaves = savesDirs[0];
    } catch {
      savesDirs = [];
    }
  }

  async function submitSetup() {
    if (busy) return;
    error = "";
    const url = apiUrl.trim();
    const dev = (deviceName || "").trim() || "My PC";
    if (!url) {
      error = "Enter the URL of your Fable Cloud Worker first.";
      return;
    }
    if (mode === "join" && !inviteCode.trim()) {
      error = "Enter the invite code from the other device.";
      return;
    }
    busy = "setup";
    try {
      if (mode === "create") {
        await api.cloudCreateWorkspace(url, (workspaceName || "").trim() || "Shared Minecraft", dev);
      } else {
        await api.cloudJoinWorkspace(url, inviteCode.trim(), dev);
      }
      try {
        localStorage.setItem("fable.cloudApiUrl", url);
      } catch {
        // ignore
      }
      await refreshCloud();
      await refreshWorkspace();
      toast(
        mode === "create" ? "Workspace created. Share the invite code with your friend." : "Joined the workspace.",
        "success",
        "Fable Cloud connected"
      );
    } catch (e) {
      error = String(e?.message || e);
      toast(error, "error", "Could not connect to Fable Cloud");
    } finally {
      busy = "";
    }
  }

  async function copyValue(key, value) {
    const ok = await copyText(value);
    if (!ok) {
      toast("Could not copy to clipboard.", "warn");
      return;
    }
    copiedKey = key;
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copiedKey = ""), 1600);
  }

  async function rotateInvite() {
    const ok = await askConfirm({
      title: "Rotate invite code?",
      message: "The old invite code stops working immediately. Devices already in the workspace stay connected.",
      confirmText: "Rotate code",
    });
    if (!ok) return;
    busy = "rotate";
    try {
      await api.cloudRotateInvite();
      await refreshWorkspace();
      toast("Invite code rotated.", "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not rotate invite code");
    } finally {
      busy = "";
    }
  }

  async function revokeDevice(d) {
    const ok = await askConfirm({
      title: `Remove ${d.name}?`,
      message: "That device loses access immediately. Its cloud locks are released and it has to rejoin with the current invite code.",
      confirmText: "Remove device",
      danger: true,
    });
    if (!ok) return;
    busy = `revoke:${d.id}`;
    try {
      await api.cloudRevokeDevice(d.id);
      await refreshWorkspace();
      await refreshCloud();
      toast(`${d.name} was removed from the workspace.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not remove device");
    } finally {
      busy = "";
    }
  }

  async function signOut() {
    const ok = await askConfirm({
      title: "Disconnect from this workspace?",
      message: "Cloud-linked servers stay on this PC but can't start until you reconnect to the workspace. Local files are not deleted.",
      confirmText: "Disconnect",
      danger: true,
    });
    if (!ok) return;
    busy = "signout";
    try {
      await api.cloudSignOut();
      await refreshCloud();
      await refreshWorkspace();
      toast("Disconnected from Fable Cloud.", "info");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not disconnect");
    } finally {
      busy = "";
    }
  }

  async function publish(server) {
    busy = `publish:${server.id}`;
    try {
      await api.cloudPublishServer(server.id);
      await refreshCloud();
      toast(`"${server.name}" is now synced with the cloud. It stays cloud-linked from now on.`, "success", "Published to cloud", 7000);
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not publish server", 8000);
    } finally {
      busy = "";
    }
  }

  async function download(remote) {
    if (busy) return;
    busy = `download:${remote.id}`;
    try {
      const cfg = await api.cloudDownloadServer(remote.id);
      await Promise.all([refreshServers(), refreshCloud()]);
      toast(`"${cfg.name}" was downloaded to this PC and is now linked to the cloud.`, "success", "Downloaded from cloud", 7000);
      navigate({ name: "server", serverId: cfg.id, tab: "overview" });
    } catch (e) {
      toast(String(e?.message || e), "error", "Download failed", 9000);
    } finally {
      busy = "";
    }
  }

  async function deleteRemote(remote) {
    const ok = await askConfirm({
      title: `Delete "${remote.name}" from the cloud?`,
      message: "All cloud snapshots for this server are deleted from the workspace. Local copies on any PC are not touched. This cannot be undone.",
      confirmText: "Delete cloud server",
      danger: true,
    });
    if (!ok) return;
    busy = `delete:${remote.id}`;
    try {
      await api.cloudDeleteRemoteServer(remote.id);
      await refreshCloud();
      toast("Cloud server deleted.", "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not delete cloud server");
    } finally {
      busy = "";
    }
  }

  async function syncNow(link) {
    busy = `sync:${link.serverId}`;
    try {
      await api.cloudSyncNow(link.serverId);
      await refreshCloud();
      toast("Synced with the cloud.", "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Sync failed", 9000);
      await refreshCloud();
    } finally {
      busy = "";
    }
  }

  async function browseSaves() {
    const picked = await pickDirectory({ title: "Select your Minecraft saves folder", mockPath: savesDirs[0] || "mock://saves" });
    if (picked) {
      selectedSaves = picked;
      if (!savesDirs.includes(picked)) savesDirs = [picked, ...savesDirs];
    }
  }

  function openCheckout(serverId) {
    checkoutServerId = checkoutServerId === serverId ? null : serverId;
    if (checkoutServerId) loadSaves();
  }

  async function checkout(link) {
    const dir = (selectedSaves || "").trim();
    if (!dir) {
      toast("Choose or browse to a Minecraft saves folder first.", "warn");
      return;
    }
    busy = `checkout:${link.serverId}`;
    try {
      await api.cloudCheckoutWorld(link.serverId, dir);
      await refreshCloud();
      checkoutServerId = null;
      toast("World copied into your singleplayer saves. The cloud is locked until you check it back in.", "success", "Checked out world", 8000);
    } catch (e) {
      toast(String(e?.message || e), "error", "Checkout failed", 9000);
    } finally {
      busy = "";
    }
  }

  async function checkin(link) {
    const ok = await askConfirm({
      title: "Check in singleplayer world?",
      message: "The world from your singleplayer save is uploaded as a new cloud revision and copied back into the server folder. The cloud unlocks afterwards.",
      confirmText: "Check in world",
    });
    if (!ok) return;
    busy = `checkin:${link.serverId}`;
    try {
      await api.cloudCheckinWorld(link.serverId);
      await refreshCloud();
      toast("World checked in. The cloud has the new world and other devices can pull it.", "success", "Check-in complete", 8000);
    } catch (e) {
      toast(String(e?.message || e), "error", "Check-in failed", 9000);
      await refreshCloud();
    } finally {
      busy = "";
    }
  }

  async function cancelCheckout(link) {
    const ok = await askConfirm({
      title: "Cancel singleplayer checkout?",
      message: "The cloud lock is released and any singleplayer changes in the copied save are NOT uploaded. The save stays in your saves folder.",
      confirmText: "Cancel checkout",
      danger: true,
    });
    if (!ok) return;
    busy = `cancel:${link.serverId}`;
    try {
      await api.cloudCancelCheckout(link.serverId);
      await refreshCloud();
      toast("Checkout cancelled; cloud unlocked.", "info");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not cancel checkout");
    } finally {
      busy = "";
    }
  }

  function stateMeta(state) {
    switch (state) {
      case "synced":
        return { label: "Synced", cls: "bg-fable-500/10 text-fable-400", Icon: CheckCircle2 };
      case "uploading":
      case "downloading":
        return { label: state === "uploading" ? "Uploading…" : "Downloading…", cls: "bg-sky-400/10 text-sky-300", Icon: Loader2 };
      case "needs_sync":
        return { label: "Needs sync", cls: "bg-amberx-400/10 text-amberx-400", Icon: AlertTriangle };
      case "conflict":
        return { label: "Conflict", cls: "bg-red-500/10 text-red-300", Icon: ShieldAlert };
      case "checked_out":
        return { label: "Singleplayer checkout", cls: "bg-violet-400/10 text-violet-300", Icon: Gamepad2 };
      default:
        return { label: state || "Unknown", cls: "bg-ink-750 text-slate-400", Icon: Cloud };
    }
  }

  function fmtCloudDate(ts) {
    if (!ts) return "—";
    try {
      return formatDate(new Date(ts * 1000).toISOString());
    } catch {
      return "—";
    }
  }

  function openLink(link) {
    navigate({ name: "server", serverId: link.serverId, tab: "overview" });
  }

  function localName(id) {
    return localServers.find((s) => s.id === id)?.name || id;
  }
</script>

<div class="scroll-area">
  <div class="mx-auto max-w-[1180px] px-6 py-7 lg:px-8">
    <div class="mb-6 flex flex-wrap items-start justify-between gap-3">
      <div>
        <div class="mb-1.5 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.16em] text-slate-400"><Cloud size={13} /> Fable Cloud</div>
        <h1 class="text-2xl font-bold tracking-tight text-white">Cloud sync &amp; host hand-off</h1>
        <p class="mt-1 max-w-2xl text-sm text-slate-500">Share servers with your friend through one workspace. Downloaded servers stay forced-synced: whoever hosts pulls the latest world and mods, takes a hosting lease, and uploads every change when they stop.</p>
      </div>
      {#if account}
        <button class="btn btn-secondary btn-sm" disabled={$cloudOverview.loading} on:click={() => { refreshCloud(); refreshWorkspace(); }}>
          {#if $cloudOverview.loading}<Loader2 size={13} class="animate-spin" />{:else}<RefreshCw size={13} />{/if} Refresh
        </button>
      {/if}
    </div>

    {#if $cloudOverview.error && account}
      <div class="mb-5 flex items-start gap-2.5 rounded-xl border border-red-500/25 bg-red-500/5 px-4 py-3 text-xs leading-relaxed text-red-300">
        <WifiOff size={15} class="mt-0.5 shrink-0" />
        <div class="flex-1">
          <span class="font-semibold">Could not reach the workspace.</span> {$cloudOverview.error}
        </div>
        <button class="btn btn-secondary btn-sm shrink-0" on:click={() => refreshCloud()}>Retry</button>
      </div>
    {/if}

    {#if !account}
      <!-- Setup -->
      <div class="grid gap-5 lg:grid-cols-[1.1fr_0.9fr]">
        <section class="card overflow-hidden">
          <div class="flex items-center gap-1 border-b border-ink-700/60 px-3 pt-3">
            <button class="tab-btn {mode === 'create' ? 'tab-btn-active' : ''}" on:click={() => (mode = "create")}><Plus size={14} /> Create a workspace</button>
            <button class="tab-btn {mode === 'join' ? 'tab-btn-active' : ''}" on:click={() => (mode = "join")}><Users size={14} /> Join with invite code</button>
          </div>
          <div class="space-y-4 p-5">
            <p class="text-xs leading-relaxed text-slate-500">
              {#if mode === "create"}
                Create a private workspace on your Cloudflare Worker. You'll get an 8-character invite code that your friend enters on their PC — no accounts or passwords needed.
              {:else}
                Enter the Worker URL and invite code from the person who created the workspace. This PC gets its own device token and can be removed later by the workspace admin.
              {/if}
            </p>
            <div>
              <label class="label" for="cloud-url">Fable Cloud Worker URL</label>
              <input id="cloud-url" class="input font-mono text-xs" placeholder="https://fable-cloud.your-name.workers.dev" bind:value={apiUrl} spellcheck="false" autocomplete="off" />
              <p class="mt-1 text-[11px] text-slate-600">Deploy the Worker from the <span class="font-mono text-slate-500">cloudflare/</span> folder once (see README), then paste its URL here.</p>
            </div>
            {#if mode === "create"}
              <div>
                <label class="label" for="cloud-ws-name">Workspace name</label>
                <input id="cloud-ws-name" class="input" placeholder="Shared Minecraft" bind:value={workspaceName} maxlength="80" />
              </div>
            {:else}
              <div>
                <label class="label" for="cloud-invite">Invite code</label>
                <input id="cloud-invite" class="input font-mono uppercase tracking-[0.2em]" placeholder="ABCD2345" bind:value={inviteCode} maxlength="16" spellcheck="false" autocomplete="off" />
              </div>
            {/if}
            <div>
              <label class="label" for="cloud-device-name">This device's name</label>
              <input id="cloud-device-name" class="input" placeholder="Vilem's Fedora PC" bind:value={deviceName} maxlength="60" />
              <p class="mt-1 text-[11px] text-slate-600">Shown to your friend when this PC holds a hosting lease or makes a snapshot.</p>
            </div>
            {#if error}
              <div class="flex items-start gap-2 rounded-xl border border-red-500/25 bg-red-500/5 px-3 py-2.5 text-xs leading-relaxed text-red-300">
                <AlertTriangle size={14} class="mt-0.5 shrink-0" /><span>{error}</span>
              </div>
            {/if}
            <button class="btn btn-primary w-full" disabled={busy === "setup"} on:click={submitSetup}>
              {#if busy === "setup"}<Loader2 size={15} class="animate-spin" /> Connecting…{:else if mode === "create"}<CloudUpload size={15} /> Create workspace{:else}<ArrowRight size={15} /> Join workspace{/if}
            </button>
          </div>
        </section>

        <div class="space-y-5">
          <section class="card p-5">
            <div class="mb-3 flex items-center gap-2"><ShieldAlert size={15} class="text-amberx-400" /><h2 class="panel-title">How forced sync works</h2></div>
            <ul class="space-y-2.5 text-xs leading-relaxed text-slate-400">
              <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span><span><span class="font-medium text-slate-300">Hosting needs internet and a lease.</span> Only one PC can host a linked server at a time. Starting requires the lease and the newest cloud revision.</span></li>
              <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span><span><span class="font-medium text-slate-300">Changes upload automatically.</span> Stopping the server (and every ~5 minutes while running) saves the world, uploads changed files as a new revision, then releases the lease.</span></li>
              <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span><span><span class="font-medium text-slate-300">No silent overwrites.</span> If both PCs changed the same server independently, Fable stops and asks you to keep this PC's copy or use the cloud copy (after a safety backup).</span></li>
              <li class="flex gap-2"><span class="mt-1.5 h-1 w-1 shrink-0 rounded-full bg-fable-400"></span><span><span class="font-medium text-slate-300">Singleplayer checkout.</span> Check out the world into a Minecraft saves folder, play, then check it back in. The cloud stays locked to you while you play.</span></li>
            </ul>
          </section>
          <section class="rounded-2xl border border-ink-700/70 bg-ink-900/30 p-5">
            <div class="mb-2 flex items-center gap-2"><Info size={15} class="text-slate-400" /><h2 class="panel-title">What gets synced</h2></div>
            <p class="text-[11.5px] leading-relaxed text-slate-500">Everything needed to run the server on the other PC: worlds, mods, plugins, configs, scripts, server jars, libraries and portable server settings. Logs, crash reports, caches, temporary files and local backups are skipped; files are content-addressed so only changes upload.</p>
          </section>
        </div>
      </div>
    {:else}
      <!-- Workspace header -->
      <section class="card mb-5 overflow-hidden">
        <div class="relative flex flex-wrap items-start justify-between gap-4 border-b border-ink-700/60 bg-gradient-to-br from-fable-500/10 via-transparent to-transparent px-5 py-4">
          <div class="flex min-w-0 items-start gap-3">
            <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl bg-fable-500/15 text-fable-400 ring-1 ring-fable-500/25"><Cloud size={20} /></div>
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="truncate text-lg font-bold text-white">{account.workspaceName}</h2>
                <span class="badge bg-fable-500/10 text-fable-400"><CheckCircle2 size={10} /> Connected</span>
              </div>
              <div class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11.5px] text-slate-500">
                <span class="inline-flex items-center gap-1"><Monitor size={12} /> {account.deviceName} <span class="text-slate-600">·</span> {isAdmin ? "admin" : "member"}</span>
                <span class="truncate font-mono text-[10.5px] text-slate-600" title={account.apiUrl}>{account.apiUrl}</span>
              </div>
            </div>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <div class="flex items-center gap-1.5 rounded-lg border border-fable-500/25 bg-fable-500/[0.05] px-2.5 py-1.5">
              <KeyRound size={12} class="text-fable-400" />
              <span class="text-[10px] font-semibold uppercase tracking-wider text-slate-500">Invite</span>
              <button class="font-mono text-sm font-bold tracking-[0.18em] text-white transition-colors hover:text-fable-300" on:click={() => copyValue("invite", account.inviteCode)} title="Copy invite code">{account.inviteCode}</button>
              <button class="btn-icon !h-6 !w-6" on:click={() => copyValue("invite", account.inviteCode)} title="Copy invite code">{#if copiedKey === "invite"}<Check size={12} class="text-fable-400" />{:else}<Copy size={12} />{/if}</button>
            </div>
            <button class="btn btn-secondary btn-sm" disabled={busy === "rotate"} on:click={rotateInvite}>{#if busy === "rotate"}<Loader2 size={12} class="animate-spin" />{:else}<RotateCw size={12} />{/if} Rotate code</button>
            <button class="btn btn-secondary btn-sm" disabled={busy === "signout"} on:click={signOut}><LogOut size={13} /> Disconnect</button>
          </div>
        </div>
        <div class="px-5 py-3.5">
          <div class="mb-2 flex items-center gap-2 text-[10.5px] font-semibold uppercase tracking-wider text-slate-600"><Users size={12} /> Devices in this workspace <span class="text-slate-700">{devices.length}</span></div>
          {#if devices.length === 0}
            <div class="text-xs text-slate-600">Loading devices…</div>
          {:else}
            <div class="grid gap-2 sm:grid-cols-2">
              {#each devices as d (d.id)}
                {@const mine = d.id === account.deviceId}
                <div class="flex items-center justify-between gap-2 rounded-xl border border-ink-700/70 bg-ink-900/40 px-3 py-2">
                  <div class="flex min-w-0 items-center gap-2.5">
                    <div class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg {mine ? 'bg-fable-500/10 text-fable-400' : 'bg-ink-750 text-slate-400'}"><Monitor size={14} /></div>
                    <div class="min-w-0">
                      <div class="flex items-center gap-1.5">
                        <span class="truncate text-xs font-semibold text-slate-200">{d.name}</span>
                        {#if mine}<span class="badge bg-fable-500/10 text-fable-400">This PC</span>{/if}
                        {#if d.role === "admin"}<span class="badge bg-amberx-400/10 text-amberx-400">Admin</span>{/if}
                      </div>
                      <div class="mt-0.5 text-[10.5px] text-slate-600">Last seen {fmtCloudDate(d.lastSeen)}</div>
                    </div>
                  </div>
                  {#if isAdmin && !mine && d.id !== $cloudWorkspace?.workspace?.ownerDeviceId}
                    <button class="btn-icon !h-7 !w-7 hover:!bg-red-500/10 hover:!text-red-400" title="Remove device" disabled={busy === `revoke:${d.id}`} on:click={() => revokeDevice(d)}>
                      {#if busy === `revoke:${d.id}`}<Loader2 size={13} class="animate-spin" />{:else}<Trash2 size={13} />{/if}
                    </button>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
      </section>

      <!-- Activity / progress -->
      {#if progressList.length > 0}
        <section class="card mb-5 p-4">
          <div class="mb-2.5 flex items-center justify-between">
            <div class="flex items-center gap-2 text-[10.5px] font-semibold uppercase tracking-wider text-slate-500"><Loader2 size={12} class="animate-spin text-fable-400" /> Cloud transfers</div>
            <button class="text-[11px] text-slate-500 hover:text-slate-300" on:click={() => clearProgress()}>Dismiss</button>
          </div>
          <div class="space-y-3">
            {#each progressList as p (p.key)}
              <div>
                <div class="mb-1 flex items-center justify-between gap-3 text-xs">
                  <span class="truncate text-slate-300">{p.message || p.phase}</span>
                  <span class="shrink-0 font-mono text-[10.5px] text-slate-600">
                    {#if p.bytesTotal > 0}{formatBytes(p.bytesDone)} / {formatBytes(p.bytesTotal)}{:else if p.total > 0}{p.done} / {p.total}{/if}
                  </span>
                </div>
                <div class="h-1.5 overflow-hidden rounded-full bg-ink-700">
                  <div class="h-full rounded-full bg-fable-400 transition-all duration-200" style="width:{Math.min(100, Math.max(3, p.bytesTotal ? (p.bytesDone / p.bytesTotal) * 100 : p.total ? (p.done / p.total) * 100 : 12))}%"></div>
                </div>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      <div class="grid gap-5 xl:grid-cols-[1.15fr_0.85fr]">
        <div class="space-y-5">
          <!-- Cloud servers -->
          <section class="card overflow-hidden">
            <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
              <div class="flex items-center gap-2"><CloudDownload size={15} class="text-fable-400" /><h2 class="panel-title">Servers in the cloud</h2><span class="badge bg-ink-750 text-slate-400">{remoteServers.length}</span></div>
              <span class="text-[11px] text-slate-600">Downloading binds a PC to the cloud copy</span>
            </div>
            {#if remoteServers.length === 0}
              <div class="px-5 py-8 text-center">
                <div class="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-2xl bg-ink-800 text-slate-500 ring-1 ring-ink-700"><CloudUpload size={20} /></div>
                <h3 class="text-sm font-semibold text-slate-200">No cloud servers yet</h3>
                <p class="mx-auto mt-1.5 max-w-sm text-xs leading-relaxed text-slate-500">Publish one of your local servers from the panel on the right. Your friend can then join this workspace and download it with the world, mods and settings.</p>
              </div>
            {:else}
              <div class="divide-y divide-ink-700/60">
                {#each remoteServers as remote (remote.id)}
                  {@const link = linkByCloud[remote.id]}
                  {@const st = link ? stateMeta(link.state) : null}
                  {@const lock = remote.lock}
                  <div class="px-5 py-4">
                    <div class="flex flex-wrap items-start justify-between gap-3">
                      <div class="flex min-w-0 items-start gap-3">
                        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-ink-800 ring-1 ring-ink-700"><LoaderBadge loader={remote.loader} size="md" /></div>
                        <div class="min-w-0">
                          <div class="flex flex-wrap items-center gap-2">
                            <h3 class="truncate text-sm font-semibold text-white">{remote.name}</h3>
                            <span class="badge bg-ink-750 text-slate-400">rev {remote.headRevision}</span>
                            {#if st}
                              <span class="badge {st.cls}"><svelte:component this={st.Icon} size={10} class={link.state === 'uploading' || link.state === 'downloading' ? 'animate-spin' : ''} /> {st.label}</span>
                            {:else}
                              <span class="badge bg-sky-400/10 text-sky-300"><Download size={10} /> Not on this PC</span>
                            {/if}
                            {#if lock}
                              <span class="badge {lock.mode === 'edit' ? 'bg-violet-400/10 text-violet-300' : 'bg-amberx-400/10 text-amberx-400'}"><Lock size={10} /> {lock.mode === "edit" ? "Checked out" : "Hosted"} by {lock.deviceName}</span>
                            {/if}
                          </div>
                          <div class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-slate-500">
                            <span>{loaderName(remote.loader)}{#if remote.loaderVersion} · {remote.loaderVersion}{/if}</span>
                            <span class="text-slate-700">|</span>
                            <span>Minecraft {remote.mcVersion}</span>
                            {#if remote.latestSnapshot}
                              <span class="text-slate-700">|</span>
                              <span>{formatBytes(remote.latestSnapshot.sizeBytes)} · {remote.latestSnapshot.fileCount} files</span>
                              <span class="text-slate-700">|</span>
                              <span>Updated {fmtCloudDate(remote.latestSnapshot.createdAt)}</span>
                            {/if}
                          </div>
                          {#if link}
                            <div class="mt-1.5 text-[11px] text-slate-500">
                              Linked to local server <button class="font-medium text-fable-400 hover:text-fable-300" on:click={() => openLink(link)}>{localName(link.serverId)}</button>
                              {#if link.lastSyncAt}<span class="text-slate-600"> · last sync {formatDate(link.lastSyncAt)}</span>{/if}
                            </div>
                            {#if link.lastError}
                              <div class="mt-1.5 flex items-start gap-1.5 text-[11px] leading-relaxed text-amberx-400"><AlertTriangle size={12} class="mt-0.5 shrink-0" /><span>{link.lastError}</span></div>
                            {/if}
                          {/if}
                        </div>
                      </div>
                      <div class="flex shrink-0 flex-wrap items-center gap-2">
                        {#if link}
                          {#if link.state === "conflict"}
                            <button class="btn btn-primary btn-sm" on:click={() => openLink(link)}><ShieldAlert size={13} /> Resolve conflict</button>
                          {:else if link.checkoutPath}
                            <button class="btn btn-primary btn-sm" on:click={() => openLink(link)}><Gamepad2 size={13} /> Open</button>
                          {:else}
                            <button class="btn btn-secondary btn-sm" disabled={busy === `sync:${link.serverId}`} on:click={() => syncNow(link)}>
                              {#if busy === `sync:${link.serverId}`}<Loader2 size={13} class="animate-spin" />{:else}<RefreshCw size={13} />{/if} Sync now
                            </button>
                            <button class="btn btn-secondary btn-sm" on:click={() => openLink(link)}><ArrowRight size={13} /> Open</button>
                          {/if}
                        {:else}
                          <button class="btn btn-primary btn-sm" disabled={busy === `download:${remote.id}` || remote.headRevision < 1} on:click={() => download(remote)} title={remote.headRevision < 1 ? "No snapshot uploaded yet" : "Download this server and stay synced with it"}>
                            {#if busy === `download:${remote.id}`}<Loader2 size={13} class="animate-spin" /> Downloading…{:else}<CloudDownload size={13} /> Download to this PC{/if}
                          </button>
                          <button class="btn-icon hover:!bg-red-500/10 hover:!text-red-400" disabled={busy === `delete:${remote.id}`} on:click={() => deleteRemote(remote)} title="Delete from cloud (admin/creator)"><Trash2 size={14} /></button>
                        {/if}
                      </div>
                    </div>

                    {#if link && link.state === "conflict"}
                      <div class="mt-3 rounded-xl border border-red-500/25 bg-red-500/[0.04] px-3.5 py-3">
                        <div class="flex items-start gap-2 text-xs leading-relaxed text-red-200">
                          <ShieldAlert size={14} class="mt-0.5 shrink-0" />
                          <span>This server changed on this PC and in the cloud. Pick which copy becomes the next cloud revision — nothing is overwritten until you choose.</span>
                        </div>
                        <div class="mt-2.5 flex flex-wrap gap-2">
                          <button class="btn btn-secondary btn-sm" disabled={busy === `resolve:${link.serverId}`} on:click={() => navigate({ name: "server", serverId: link.serverId, tab: "overview" })}>Resolve in server overview <ArrowRight size={12} /></button>
                        </div>
                      </div>
                    {/if}

                    {#if link && (link.state === "checked_out" || link.checkoutPath)}
                      <div class="mt-3 rounded-xl border border-violet-400/25 bg-violet-400/[0.045] px-3.5 py-3">
                        <div class="flex flex-wrap items-start justify-between gap-3">
                          <div class="flex min-w-0 items-start gap-2 text-xs leading-relaxed text-violet-200">
                            <Gamepad2 size={14} class="mt-0.5 shrink-0" />
                            <div class="min-w-0">
                              <div class="font-semibold">Singleplayer checkout active</div>
                              <div class="mt-0.5 break-all font-mono text-[10.5px] text-slate-400">{link.checkoutPath}</div>
                              <div class="mt-0.5 text-[11px] text-slate-500">Play in singleplayer, then upload the world changes. The cloud stays locked so nobody else can host or pull until you check in or cancel.</div>
                            </div>
                          </div>
                          <div class="flex shrink-0 flex-wrap gap-2">
                            <button class="btn btn-primary btn-sm" disabled={busy === `checkin:${link.serverId}` || link.state === "uploading"} on:click={() => checkin(link)}>
                              {#if busy === `checkin:${link.serverId}` || link.state === "uploading"}<Loader2 size={13} class="animate-spin" /> Checking in…{:else}<CloudUpload size={13} /> Upload world changes{/if}
                            </button>
                            <button class="btn btn-secondary btn-sm" disabled={busy === `cancel:${link.serverId}`} on:click={() => cancelCheckout(link)}><XCircle size={13} /> Cancel</button>
                          </div>
                        </div>
                      </div>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}
          </section>
        </div>

        <!-- Right column: local servers to publish + checkout -->
        <div class="space-y-5">
          <section class="card overflow-hidden">
            <div class="flex items-center justify-between border-b border-ink-700/60 px-5 py-3.5">
              <div class="flex items-center gap-2"><CloudUpload size={15} class="text-fable-400" /><h2 class="panel-title">Publish a local server</h2><span class="badge bg-ink-750 text-slate-400">{unlinkedLocal.length}</span></div>
            </div>
            {#if unlinkedLocal.length === 0}
              <div class="px-5 py-6 text-center text-xs leading-relaxed text-slate-500">
                {#if localServers.length === 0}Create a server first, then publish it here to share it with your friend.{:else}Every local server is already linked to the cloud.{/if}
              </div>
            {:else}
              <div class="divide-y divide-ink-700/60">
                {#each unlinkedLocal as s (s.id)}
                  <div class="flex items-center justify-between gap-3 px-5 py-3">
                    <div class="flex min-w-0 items-center gap-2.5">
                      <LoaderBadge loader={s.loader} size="sm" />
                      <div class="min-w-0">
                        <div class="truncate text-[13px] font-semibold text-slate-200">{s.name}</div>
                        <div class="truncate text-[10.5px] text-slate-600">{loaderName(s.loader)} · {s.mcVersion} · port {s.port}</div>
                      </div>
                    </div>
                    <button class="btn btn-secondary btn-sm shrink-0" disabled={busy === `publish:${s.id}`} on:click={() => publish(s)}>
                      {#if busy === `publish:${s.id}`}<Loader2 size={13} class="animate-spin" /> Uploading…{:else}<Upload size={13} /> Publish{/if}
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
            <div class="border-t border-ink-700/60 bg-ink-900/30 px-5 py-3 text-[11px] leading-relaxed text-slate-500">
              Publishing uploads the full portable server (world, mods, configs, jars and library files). Files are stored by SHA-256 hash, so later syncs only upload what changed.
            </div>
          </section>

          <!-- Checkout picker for linked servers -->
          <section class="card p-5">
            <div class="mb-3 flex items-center gap-2"><Gamepad2 size={15} class="text-violet-300" /><h2 class="panel-title">Play a server world in singleplayer</h2></div>
            {#if links.length === 0}
              <p class="text-xs leading-relaxed text-slate-500">Link a server first. Then you can copy its world into a Minecraft saves folder, play singleplayer, and upload the world back to the cloud.</p>
            {:else}
              <p class="text-[11.5px] leading-relaxed text-slate-500">Check out the main world (<span class="font-mono text-slate-400">level-name</span>) of a synced server. Nether/End folders used by Paper-style servers stay on the server and are not merged into the singleplayer save.</p>
              <div class="mt-3 space-y-2">
                {#each links as link (link.serverId)}
                  <div class="rounded-xl border border-ink-700/70 bg-ink-900/40 px-3 py-2.5">
                    <div class="flex items-center justify-between gap-2">
                      <div class="min-w-0">
                        <div class="truncate text-xs font-semibold text-slate-200">{localName(link.serverId)}</div>
                        <div class="text-[10.5px] text-slate-600">rev {link.baseRevision} · {stateMeta(link.state).label}</div>
                      </div>
                      {#if link.checkoutPath}
                        <span class="badge bg-violet-400/10 text-violet-300"><Gamepad2 size={10} /> Checked out</span>
                      {:else if link.state === "conflict"}
                        <span class="badge bg-red-500/10 text-red-300"><ShieldAlert size={10} /> Resolve first</span>
                      {:else}
                        <button class="btn btn-secondary btn-sm shrink-0" on:click={() => openCheckout(link.serverId)}>{checkoutServerId === link.serverId ? "Close" : "Check out world"}</button>
                      {/if}
                    </div>
                    {#if checkoutServerId === link.serverId && !link.checkoutPath}
                      <div class="mt-3 space-y-2 border-t border-ink-700/60 pt-3">
                        <label class="label" for={`saves-${link.serverId}`}>Minecraft saves folder</label>
                        <div class="flex gap-1.5">
                          <select id={`saves-${link.serverId}`} class="input min-w-0 flex-1 text-[11px]" bind:value={selectedSaves}>
                            {#if savesDirs.length === 0}<option value="">No saves folder detected — browse…</option>{/if}
                            {#each savesDirs as dir (dir)}<option value={dir}>{dir}</option>{/each}
                          </select>
                          <button class="btn btn-secondary btn-sm shrink-0" on:click={browseSaves} title="Browse for a saves folder"><FolderOpen size={13} /></button>
                        </div>
                        <p class="text-[10.5px] leading-relaxed text-slate-600">Fable copies the world into <span class="font-mono text-slate-500">&lt;saves folder&gt;/{"{server name}"}</span>. Stop the server before checking out; the cloud is locked while you play.</p>
                        <button class="btn btn-primary btn-sm w-full" disabled={busy === `checkout:${link.serverId}`} on:click={() => checkout(link)}>
                          {#if busy === `checkout:${link.serverId}`}<Loader2 size={13} class="animate-spin" /> Copying world…{:else}<Download size={13} /> Copy world to saves folder{/if}
                        </button>
                      </div>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}
          </section>

          <section class="rounded-2xl border border-ink-700/70 bg-ink-900/30 p-5">
            <div class="mb-2 flex items-center gap-2"><Info size={15} class="text-slate-400" /><h2 class="panel-title">Shared servers stay on the cloud</h2></div>
            <p class="text-[11.5px] leading-relaxed text-slate-500">Once a server is downloaded or published here it has no normal "local only" mode. Starting it checks the lease and syncs from the cloud first. To leave the cloud for good, open the server overview and use <span class="font-medium text-slate-400">Unlink from cloud</span> (destructive, keeps the local files).</p>
          </section>
        </div>
      </div>
    {/if}
  </div>
</div>
