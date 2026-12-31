<script>
  import { onMount, onDestroy } from "svelte";
  import { Loader2 } from "lucide-svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import ConfirmDialog from "./lib/components/ConfirmDialog.svelte";
  import TextPrompt from "./lib/components/TextPrompt.svelte";
  import CreateServerWizard from "./lib/components/CreateServerWizard.svelte";
  import UpdatePopup from "./lib/components/UpdatePopup.svelte";
  import Dashboard from "./views/Dashboard.svelte";
  import ServerView from "./views/ServerView.svelte";
  import Discover from "./views/Discover.svelte";
  import AppSettings from "./views/AppSettings.svelte";
  import Cloud from "./views/Cloud.svelte";
  import { route, appReady, syncRouteFromHash, initData, bindEvents } from "./lib/stores.js";
  import { bindCloudEvents } from "./lib/cloudStore.js";
  import { checkForUpdates } from "./lib/updater.js";

  let updateTimer = null;

  onMount(() => {
    window.addEventListener("hashchange", syncRouteFromHash);
    syncRouteFromHash();
    initData().then(() => bindEvents());
    bindCloudEvents();
    // Silent startup update check; the popup appears only when a newer release exists.
    updateTimer = setTimeout(() => {
      checkForUpdates({ silent: true });
    }, 3500);
  });

  onDestroy(() => {
    window.removeEventListener("hashchange", syncRouteFromHash);
    if (updateTimer) clearTimeout(updateTimer);
  });
</script>

<div class="flex h-screen w-screen overflow-hidden bg-ink-950 text-slate-200">
  <Sidebar />
  <main class="relative flex min-w-0 flex-1 flex-col overflow-hidden">
    {#if !$appReady}
      <div class="flex h-full flex-col items-center justify-center">
        <img src="/logo.png" alt="" class="h-14 w-14 rounded-2xl opacity-90 shadow-[0_10px_30px_-10px_rgba(69,216,124,0.6)]" />
        <div class="mt-4 flex items-center gap-2 text-sm text-slate-400"><Loader2 size={15} class="animate-spin text-fable-400" /> Loading your servers…</div>
      </div>
    {:else if $route.name === "server"}
      <ServerView />
    {:else if $route.name === "discover"}
      <Discover />
    {:else if $route.name === "settings"}
      <AppSettings />
    {:else if $route.name === "cloud"}
      <Cloud />
    {:else}
      <Dashboard />
    {/if}
  </main>
</div>

<CreateServerWizard />
<UpdatePopup />
<ConfirmDialog />
<TextPrompt />
<Toasts />
