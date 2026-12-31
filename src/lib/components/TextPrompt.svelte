<script>
  import Modal from "./Modal.svelte";
  import { promptState } from "../stores.js";

  let value = "";
  let lastState = null;
  $: if ($promptState && $promptState !== lastState) {
    lastState = $promptState;
    value = $promptState.value ?? "";
    setTimeout(() => {
      const el = document.getElementById("text-prompt-input");
      if (el) {
        el.focus();
        el.select();
      }
    });
  }
  $: valid = $promptState ? ($promptState.allowEmpty ? true : value.trim().length > 0) : false;
  $: invalidMsg = $promptState?.validate ? $promptState.validate(value.trim()) : null;

  function cancel() {
    lastState = null;
    $promptState?.resolve(null);
  }
  function submit() {
    if (!$promptState || !valid || invalidMsg) return;
    const v = value.trim();
    const state = $promptState;
    lastState = null;
    state.resolve(v);
  }
</script>

<Modal show={!!$promptState} title={$promptState?.title || ""} size="sm" onClose={cancel}>
  {#if $promptState}
    <form on:submit|preventDefault={submit}>
      {#if $promptState.message}<p class="mb-3 text-sm leading-relaxed text-slate-400">{$promptState.message}</p>{/if}
      {#if $promptState.label}<label class="label" for="text-prompt-input">{$promptState.label}</label>{/if}
      <input
        id="text-prompt-input"
        class="input {$promptState.mono ? 'font-mono text-[13px]' : ''}"
        bind:value
        placeholder={$promptState.placeholder || ""}
        autocomplete="off"
        spellcheck="false"
      />
      {#if invalidMsg && value.trim().length > 0}
        <p class="mt-1.5 text-xs text-red-400">{invalidMsg}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <button type="button" class="btn btn-secondary" on:click={cancel}>Cancel</button>
        <button type="submit" class="btn btn-primary" disabled={!valid || !!invalidMsg}>{$promptState.confirmText || "Save"}</button>
      </div>
    </form>
  {/if}
</Modal>
