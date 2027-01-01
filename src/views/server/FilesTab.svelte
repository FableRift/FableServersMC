<script>
  import { onMount, tick } from "svelte";
  import {
    Folder, FolderOpen, FileText, File, FileCode2, FileArchive, ChevronRight, ChevronLeft,
    RefreshCw, FolderPlus, FilePlus, Upload, Download, Save, Undo2, Pencil, Trash2, Loader2,
    HardDrive, AlertTriangle, X, Home, Clock, ExternalLink, RotateCcw,
  } from "lucide-svelte";
  import { api, pickFiles, pickSavePath } from "../../lib/api.js";
  import { toast, askConfirm, askText, formatBytes, formatDate } from "../../lib/stores.js";

  export let server;

  let currentDir = "";
  let entries = [];
  let loadingDir = true;
  let dirError = "";
  let selected = null; // FileEntry
  let loadingFile = false;
  let fileError = "";
  let editorContent = "";
  let originalContent = "";
  let truncated = false;
  let fileSize = 0;
  let saving = false;
  let uploading = false;
  let rowBusy = null;

  $: dirty = !!selected && !fileError && !truncated && editorContent !== originalContent;
  $: breadcrumbs = buildBreadcrumbs(currentDir);
  $: editable = !!selected && !fileError && !truncated && !loadingFile;

  function buildBreadcrumbs(dir) {
    const parts = dir ? dir.split("/").filter(Boolean) : [];
    const out = [];
    let acc = "";
    for (const p of parts) {
      acc = acc ? `${acc}/${p}` : p;
      out.push({ name: p, path: acc });
    }
    return out;
  }

  function joinPath(dir, name) {
    return dir ? `${dir}/${name}` : name;
  }

  function parentOf(path) {
    const idx = path.lastIndexOf("/");
    return idx === -1 ? "" : path.slice(0, idx);
  }

  onMount(() => {
    loadDir("");
  });

  async function confirmDiscard() {
    if (!dirty) return true;
    return await askConfirm({
      title: "Discard unsaved changes?",
      message: `${selected?.name} has unsaved edits. If you continue, those changes will be lost.`,
      confirmText: "Discard changes",
      cancelText: "Keep editing",
      danger: true,
    });
  }

  async function loadDir(dir) {
    loadingDir = true;
    dirError = "";
    try {
      const list = await api.listDir(server.id, dir);
      entries = list;
    } catch (e) {
      dirError = String(e?.message || e);
      entries = [];
    } finally {
      loadingDir = false;
    }
  }

  async function openDir(dir) {
    if (dir === currentDir) return;
    if (!(await confirmDiscard())) return;
    currentDir = dir;
    selected = null;
    fileError = "";
    resetEditor();
    await loadDir(dir);
  }

  function resetEditor() {
    editorContent = "";
    originalContent = "";
    truncated = false;
    fileSize = 0;
  }

  async function openFile(entry) {
    if (selected?.path === entry.path) return;
    if (!(await confirmDiscard())) return;
    selected = entry;
    loadingFile = true;
    fileError = "";
    resetEditor();
    try {
      const res = await api.readTextFile(server.id, entry.path);
      editorContent = res.content;
      originalContent = res.content;
      truncated = !!res.truncated;
      fileSize = res.size || entry.size;
    } catch (e) {
      fileError = String(e?.message || e);
    } finally {
      loadingFile = false;
    }
  }

  async function saveFile() {
    if (!editable || saving) return;
    saving = true;
    try {
      await api.writeTextFile(server.id, selected.path, editorContent);
      originalContent = editorContent;
      selected = { ...selected, size: new Blob([editorContent]).size };
      entries = entries.map((e) => (e.path === selected.path ? { ...e, size: selected.size } : e));
      toast(`${selected.name} saved.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not save file", 7000);
    } finally {
      saving = false;
    }
  }

  function revertFile() {
    editorContent = originalContent;
  }

  async function downloadFile() {
    if (!selected) return;
    try {
      const dest = await pickSavePath({ defaultPath: selected.name, title: "Save a copy" });
      if (!dest) return;
      await api.copyFileOut(server.id, selected.path, dest);
      toast(`Saved a copy of ${selected.name}.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not download file");
    }
  }

  function validateName(name) {
    if (!name) return "Name is required";
    if (name === "." || name === ".." || name.includes("/") || name.includes("\\")) return "Name cannot contain slashes or be . / ..";
    return null;
  }

  async function newFile() {
    const name = await askText({ title: "New file", message: `Create a file in ${currentDir ? `/${currentDir}` : "the server folder"}`, label: "File name", placeholder: "e.g. notes.txt", confirmText: "Create file", mono: true, validate: validateName });
    if (!name) return;
    const rel = joinPath(currentDir, name);
    try {
      await api.writeTextFile(server.id, rel, "");
      await loadDir(currentDir);
      const targetDir = parentOf(rel);
      if (targetDir !== currentDir) { currentDir = targetDir; await loadDir(targetDir); }
      const entry = entries.find((e) => e.path === rel);
      if (entry) await openFile(entry);
      toast(`${name} created.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not create file");
    }
  }

  async function newFolder() {
    const name = await askText({ title: "New folder", message: `Create a folder in ${currentDir ? `/${currentDir}` : "the server folder"}`, label: "Folder name", placeholder: "e.g. config", confirmText: "Create folder", mono: true, validate: validateName });
    if (!name) return;
    try {
      await api.createDir(server.id, joinPath(currentDir, name));
      await loadDir(currentDir);
      toast(`Folder ${name} created.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not create folder");
    }
  }

  async function renameEntry(entry) {
    const name = await askText({
      title: `Rename ${entry.isDir ? "folder" : "file"}`,
      label: "New name",
      value: entry.name,
      mono: true,
      confirmText: "Rename",
      validate: (v) => validateName(v) || (v === entry.name ? "Enter a different name" : null),
    });
    if (!name) return;
    const to = joinPath(parentOf(entry.path), name);
    rowBusy = entry.path;
    try {
      await api.renamePath(server.id, entry.path, to);
      if (selected?.path === entry.path) {
        selected = { ...selected, path: to, name };
        originalContent = editorContent;
      }
      await loadDir(currentDir);
      toast(`Renamed to ${name}.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not rename");
    } finally {
      rowBusy = null;
    }
  }

  async function deleteEntry(entry) {
    const ok = await askConfirm({
      title: `Delete ${entry.isDir ? "folder" : "file"} “${entry.name}”?`,
      message: entry.isDir ? "The folder and everything inside it will be permanently deleted from the server directory." : "The file will be permanently deleted from the server directory.",
      confirmText: "Delete permanently",
      danger: true,
    });
    if (!ok) return;
    rowBusy = entry.path;
    try {
      await api.deletePath(server.id, entry.path);
      if (selected && (selected.path === entry.path || selected.path.startsWith(entry.path + "/"))) {
        selected = null;
        resetEditor();
        fileError = "";
      }
      await loadDir(currentDir);
      toast(`${entry.name} deleted.`, "success");
    } catch (e) {
      toast(String(e?.message || e), "error", "Could not delete");
    } finally {
      rowBusy = null;
    }
  }

  async function uploadFiles() {
    if (uploading) return;
    try {
      const picked = await pickFiles({ title: "Upload files to " + (currentDir || "server folder"), multiple: true });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      uploading = true;
      let ok = 0;
      for (const p of paths) {
        try {
          await api.copyLocalFile(server.id, currentDir, p);
          ok++;
        } catch (e) {
          toast(String(e?.message || e), "error", "Could not upload file", 7000);
        }
      }
      if (ok > 0) toast(`${ok} file${ok === 1 ? "" : "s"} uploaded to ${currentDir ? `/${currentDir}` : "the server folder"}.`, "success");
      await loadDir(currentDir);
    } catch (e) {
      toast(String(e?.message || e), "error");
    } finally {
      uploading = false;
    }
  }

  async function openFolderExternal() {
    try {
      await api.openServerPath(server.id, currentDir);
    } catch (e) {
      toast(String(e?.message || e), "warn");
    }
  }

  function fileIcon(entry) {
    if (entry.isDir) return Folder;
    const lower = entry.name.toLowerCase();
    if (lower.endsWith(".jar")) return FileArchive;
    if (/\.(properties|yml|yaml|json|json5|toml|conf|cfg|ini|txt|md|log|sh|bat|xml|mcfunction|ts|js|css|html)$/.test(lower) || lower === "eula.txt") return FileCode2;
    return FileText;
  }

  function fileColor(entry) {
    if (entry.isDir) return "text-amberx-400";
    const lower = entry.name.toLowerCase();
    if (lower.endsWith(".jar") || lower.endsWith(".zip")) return "text-violet-300";
    if (/\.(properties|yml|yaml|json|toml|conf|cfg|ini)$/.test(lower)) return "text-sky-300";
    return "text-slate-400";
  }

  function onKeydown(e) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      if (selected) {
        e.preventDefault();
        saveFile();
      }
    }
  }
</script>

<svelte:window on:keydown={onKeydown} />

<div class="mx-auto flex h-full w-full min-w-0 max-w-[1440px] flex-col gap-3 p-5">
  <!-- Toolbar -->
  <div class="card flex shrink-0 flex-wrap items-center gap-2 px-3.5 py-2.5">
    <button class="btn-icon" disabled={!currentDir} on:click={() => openDir(parentOf(currentDir))} title="Go to parent folder"><ChevronLeft size={17} /></button>
    <div class="flex min-w-0 flex-1 flex-wrap items-center gap-0.5 text-[12.5px]">
      <button class="inline-flex items-center gap-1.5 rounded-md px-2 py-1 font-medium text-slate-300 transition-colors hover:bg-ink-750 hover:text-white" on:click={() => openDir("")}>
        <HardDrive size={13} class="text-fable-400" /> {server.name}
      </button>
      {#each breadcrumbs as b (b.path)}
        <ChevronRight size={12} class="shrink-0 text-slate-600" />
        <button class="max-w-[170px] truncate rounded-md px-2 py-1 font-medium transition-colors {b.path === currentDir ? 'text-white' : 'text-slate-400 hover:bg-ink-750 hover:text-slate-200'}" on:click={() => openDir(b.path)} title={b.path}>{b.name}</button>
      {/each}
    </div>
    <div class="flex flex-wrap items-center gap-1.5">
      <button class="btn btn-secondary btn-sm" on:click={newFile}><FilePlus size={13} /> New file</button>
      <button class="btn btn-secondary btn-sm" on:click={newFolder}><FolderPlus size={13} /> New folder</button>
      <button class="btn btn-secondary btn-sm" disabled={uploading} on:click={uploadFiles}>
        {#if uploading}<Loader2 size={13} class="animate-spin" />{:else}<Upload size={13} />{/if} Upload
      </button>
      <button class="btn-icon" on:click={() => loadDir(currentDir)} title="Refresh folder"><RefreshCw size={15} class={loadingDir ? "animate-spin" : ""} /></button>
      <button class="btn-icon" on:click={openFolderExternal} title="Open this folder in your file manager"><ExternalLink size={15} /></button>
    </div>
  </div>

  <div class="grid min-h-0 flex-1 gap-4 lg:grid-cols-[minmax(330px,0.88fr)_1.12fr]">
    <!-- File list -->
    <div class="card flex min-h-0 flex-col overflow-hidden">
      <div class="grid shrink-0 grid-cols-[1fr_74px_108px_56px] items-center gap-2 border-b border-ink-700/70 bg-ink-900/40 px-3.5 py-2 text-[10.5px] font-semibold uppercase tracking-wider text-slate-600">
        <span>Name</span><span class="text-right">Size</span><span class="text-right">Modified</span><span></span>
      </div>
      <div class="scroll-area">
        {#if dirError}
          <div class="flex flex-col items-center px-6 py-12 text-center">
            <AlertTriangle size={20} class="mb-2 text-red-400" />
            <p class="text-xs text-slate-300">Could not open this folder</p>
            <p class="mt-1 break-words text-[11px] text-slate-500">{dirError}</p>
          </div>
        {:else if loadingDir && entries.length === 0}
          <div class="space-y-1.5 p-3">
            {#each Array(7) as _}<div class="flex items-center gap-3 px-1 py-1.5"><div class="h-5 w-5 skeleton"></div><div class="h-3.5 flex-1 skeleton"></div><div class="h-3 w-12 skeleton"></div></div>{/each}
          </div>
        {:else if entries.length === 0}
          <div class="flex flex-col items-center px-6 py-12 text-center">
            <div class="mb-3 flex h-11 w-11 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-slate-500"><FolderOpen size={20} /></div>
            <p class="text-sm font-medium text-slate-200">This folder is empty</p>
            <p class="mt-1 max-w-[230px] text-xs leading-relaxed text-slate-500">Upload files or create a new file or folder here.</p>
          </div>
        {:else}
          {#each entries as entry (entry.path)}
            {@const Icon = fileIcon(entry)}
            <div
              class="group grid cursor-pointer grid-cols-[1fr_74px_108px_56px] items-center gap-2 border-b border-ink-800/60 px-3.5 py-2 transition-colors {selected?.path === entry.path ? 'bg-fable-500/[0.08]' : 'hover:bg-ink-800/50'}"
              role="button"
              tabindex="0"
              on:click={() => (entry.isDir ? openDir(entry.path) : openFile(entry))}
              on:keydown={(e) => e.key === "Enter" && (entry.isDir ? openDir(entry.path) : openFile(entry))}
            >
              <div class="flex min-w-0 items-center gap-2.5">
                {#if rowBusy === entry.path}
                  <Loader2 size={15} class="shrink-0 animate-spin text-slate-500" />
                {:else}
                  <Icon size={16} class="shrink-0 {fileColor(entry)}" />
                {/if}
                <span class="truncate text-[12.5px] font-medium {entry.isDir ? 'text-slate-100' : selected?.path === entry.path ? 'text-white' : 'text-slate-300'}">{entry.name}</span>
              </div>
              <span class="text-right font-mono text-[10.5px] text-slate-500">{entry.isDir ? "—" : formatBytes(entry.size)}</span>
              <span class="text-right text-[10.5px] text-slate-500">{entry.modified ? formatDate(new Date(entry.modified * 1000).toISOString(), false) : "—"}</span>
              <div class="flex items-center justify-end gap-0.5 opacity-0 transition-opacity group-hover:opacity-100">
                <button class="btn-icon !h-6 !w-6" title={`Rename ${entry.name}`} on:click={(e) => { e.stopPropagation(); renameEntry(entry); }}><Pencil size={12} /></button>
                <button class="btn-icon !h-6 !w-6 hover:!bg-red-500/10 hover:!text-red-400" title={`Delete ${entry.name}`} on:click={(e) => { e.stopPropagation(); deleteEntry(entry); }}><Trash2 size={12} /></button>
              </div>
            </div>
          {/each}
        {/if}
      </div>
      <div class="flex shrink-0 items-center justify-between border-t border-ink-700/60 bg-ink-900/30 px-3.5 py-2 text-[10.5px] text-slate-600">
        <span>{entries.length} item{entries.length === 1 ? "" : "s"}</span>
        <span class="truncate font-mono">/{currentDir}</span>
      </div>
    </div>

    <!-- Editor / viewer -->
    <div class="card flex min-h-0 flex-col overflow-hidden">
      {#if !selected}
        <div class="flex flex-1 flex-col items-center justify-center px-6 py-12 text-center">
          <div class="mb-3 flex h-12 w-12 items-center justify-center rounded-2xl border border-ink-600 bg-ink-800 text-slate-500"><FileCode2 size={22} /></div>
          <h3 class="text-sm font-semibold text-slate-200">Select a file to view or edit</h3>
          <p class="mt-1.5 max-w-xs text-xs leading-relaxed text-slate-500">Text files up to 2 MB can be edited right here with <span class="kbd">Ctrl</span> + <span class="kbd">S</span>. Configs, logs, whitelist, scripts and more are all fair game.</p>
          <div class="mt-5 grid max-w-sm grid-cols-2 gap-2 text-left text-[11px] text-slate-500">
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><span class="font-mono text-slate-400">server.properties</span><br />Guided editor in Properties</div>
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><span class="font-mono text-slate-400">config/</span><br />Plugin &amp; mod configs</div>
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><span class="font-mono text-slate-400">logs/latest.log</span><br />Latest server log</div>
            <div class="rounded-lg border border-ink-700/70 bg-ink-900/40 px-2.5 py-2"><span class="font-mono text-slate-400">ops.json</span><br />Operators list</div>
          </div>
        </div>
      {:else}
        <div class="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-ink-700/70 bg-ink-900/40 px-4 py-2.5">
          <div class="flex min-w-0 items-center gap-2.5">
            <svelte:component this={fileIcon(selected)} size={16} class="{fileColor(selected)} shrink-0" />
            <div class="min-w-0">
              <div class="flex items-center gap-2">
                <span class="truncate text-[13px] font-semibold text-white">{selected.name}</span>
                {#if dirty}<span class="badge bg-amberx-400/10 text-amberx-400">Unsaved</span>{/if}
                {#if truncated}<span class="badge bg-amberx-400/10 text-amberx-400">Truncated</span>{/if}
              </div>
              <div class="truncate font-mono text-[10.5px] text-slate-600" title={selected.path}>{selected.path} · {formatBytes(selected.size || fileSize)}</div>
            </div>
          </div>
          <div class="flex items-center gap-1.5">
            {#if editable && dirty}
              <button class="btn btn-ghost btn-sm" on:click={revertFile} disabled={saving} title="Revert changes"><Undo2 size={13} /> Revert</button>
              <button class="btn btn-primary btn-sm" on:click={saveFile} disabled={saving}>
                {#if saving}<Loader2 size={13} class="animate-spin" />{:else}<Save size={13} />{/if} Save
              </button>
            {/if}
            <button class="btn-icon" on:click={downloadFile} title="Download a copy"><Download size={15} /></button>
            <button class="btn-icon" on:click={() => { if (!dirty) { selected = null; resetEditor(); fileError = ""; } else openFile(selected); }} title="Close file" disabled={dirty}><X size={15} /></button>
          </div>
        </div>

        {#if loadingFile}
          <div class="flex flex-1 flex-col items-center justify-center text-slate-500">
            <Loader2 size={22} class="mb-2 animate-spin text-fable-400" />
            <span class="text-xs">Opening {selected.name}…</span>
          </div>
        {:else if fileError}
          <div class="flex flex-1 flex-col items-center justify-center px-6 py-10 text-center">
            <div class="mb-3 flex h-11 w-11 items-center justify-center rounded-2xl bg-amberx-400/10 text-amberx-400 ring-1 ring-amberx-400/25"><File size={20} /></div>
            <h3 class="text-sm font-semibold text-slate-200">Can't edit this file as text</h3>
            <p class="mt-1.5 max-w-sm break-words text-xs leading-relaxed text-slate-500">{fileError}</p>
            <button class="btn btn-secondary btn-sm mt-4" on:click={downloadFile}><Download size={13} /> Download a copy</button>
          </div>
        {:else}
          {#if truncated}
            <div class="flex shrink-0 items-start gap-2 border-b border-amberx-400/20 bg-amberx-400/5 px-4 py-2.5 text-[11.5px] leading-relaxed text-amberx-400">
              <AlertTriangle size={14} class="mt-0.5 shrink-0" />
              <span>This file is larger than 2 MB, so only the beginning is shown (read-only). Download it or edit it in an external editor to change it.</span>
            </div>
          {/if}
          <textarea
            class="console-scroll min-h-0 flex-1 resize-none bg-[#07090c] p-4 font-mono text-[12px] leading-[1.7] text-slate-200 placeholder:text-slate-600 focus:outline-none {!editable ? 'opacity-80' : ''}"
            spellcheck="false"
            autocomplete="off"
            autocapitalize="off"
            wrap="off"
            readonly={!editable}
            bind:value={editorContent}
            aria-label="File editor"
          ></textarea>
          <div class="flex shrink-0 items-center justify-between border-t border-ink-700/60 bg-ink-900/30 px-4 py-2 text-[10.5px] text-slate-600">
            <span>{#if truncated}Preview of first 2 MB{:else}{editorContent.split("\n").length} lines · {formatBytes(new Blob([editorContent]).size)} · UTF-8{/if}</span>
            <span>{#if editable}Press <span class="kbd">Ctrl</span> + <span class="kbd">S</span> to save{:else}Read-only{/if}</span>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>
