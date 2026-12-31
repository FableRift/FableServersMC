<script>
  import { AlertTriangle } from "lucide-svelte";
  import Modal from "./Modal.svelte";
  import { confirmState } from "../stores.js";

  function cancel() {
    $confirmState?.resolve(false);
  }
  function accept() {
    $confirmState?.resolve(true);
  }
</script>

<Modal show={!!$confirmState} title={$confirmState?.title || ""} size="sm" onClose={cancel}>
  {#if $confirmState}
    <div class="flex gap-3.5">
      {#if $confirmState.danger}
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-red-500/10 text-red-400 ring-1 ring-red-500/25">
          <AlertTriangle size={20} />
        </div>
      {/if}
      <div class="min-w-0 flex-1">
        <p class="whitespace-pre-line text-sm leading-relaxed text-slate-300">{$confirmState.message}</p>
        {#if $confirmState.detail}
          <p class="mt-2 whitespace-pre-line break-words rounded-lg border border-ink-700 bg-ink-900/70 px-3 py-2 font-mono text-[11.5px] leading-relaxed text-slate-400">{$confirmState.detail}</p>
        {/if}
      </div>
    </div>
    <div class="mt-5 flex justify-end gap-2">
      <button class="btn btn-secondary" on:click={cancel}>{$confirmState.cancelText || "Cancel"}</button>
      <button class="btn {$confirmState.danger ? 'btn-danger-solid' : 'btn-primary'}" on:click={accept}>
        {$confirmState.confirmText || "Confirm"}
      </button>
    </div>
  {/if}
</Modal>
