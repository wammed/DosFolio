<script lang="ts">
  import { tick } from "svelte";

  interface Props {
    open: boolean;
    title: string;
    hasPath: boolean;
    saving?: boolean;
    onSave: () => void;
    onDiscard: () => void;
    onCancel: () => void;
  }

  let { open, title, hasPath, saving = false, onSave, onDiscard, onCancel }: Props = $props();

  let saveBtnEl: HTMLButtonElement | undefined = $state();
  let discardBtnEl: HTMLButtonElement | undefined = $state();
  let cancelBtnEl: HTMLButtonElement | undefined = $state();

  $effect(() => {
    if (open) {
      void tick().then(() => {
        cancelBtnEl?.focus();
      });
    }
  });

  function focusableButtons(): HTMLButtonElement[] {
    const list: HTMLButtonElement[] = [];
    if (hasPath && saveBtnEl && !saveBtnEl.disabled) list.push(saveBtnEl);
    if (discardBtnEl && !discardBtnEl.disabled) list.push(discardBtnEl);
    if (cancelBtnEl && !cancelBtnEl.disabled) list.push(cancelBtnEl);
    return list;
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.isComposing) return;

    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      if (!saving) onCancel();
      return;
    }

    if (event.key === "Tab") {
      const buttons = focusableButtons();
      if (buttons.length === 0) return;
      event.preventDefault();
      event.stopPropagation();
      const active = document.activeElement;
      const idx = buttons.indexOf(active as HTMLButtonElement);
      const nextIdx = event.shiftKey
        ? idx <= 0
          ? buttons.length - 1
          : idx - 1
        : idx === -1 || idx >= buttons.length - 1
          ? 0
          : idx + 1;
      buttons[nextIdx].focus();
    }
  }
</script>

{#if open}
  <div
    class="backdrop"
    role="presentation"
    onpointerdown={(e) => e.stopPropagation()}
    onclick={(e) => {
      if (e.target === e.currentTarget && !saving) onCancel();
    }}
  >
    <div
      class="modal"
      role="dialog"
      aria-modal="true"
      aria-labelledby="unsaved-close-title"
      tabindex="-1"
      onkeydown={handleKeydown}
    >
      <p id="unsaved-close-title" class="message">"{title}" has unsaved changes.</p>
      <div class="actions">
        {#if hasPath}
          <button
            bind:this={saveBtnEl}
            class="btn btn-save"
            disabled={saving}
            onclick={onSave}
          >
            {saving ? "Saving…" : "Save"}
          </button>
        {/if}
        <button
          bind:this={discardBtnEl}
          class="btn btn-discard"
          disabled={saving}
          onclick={onDiscard}
        >
          Discard
        </button>
        <button
          bind:this={cancelBtnEl}
          class="btn btn-cancel"
          disabled={saving}
          onclick={onCancel}
        >
          Cancel
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: #0006;
    display: flex;
    justify-content: center;
    align-items: center;
    z-index: 1000;
  }

  .modal {
    width: min(440px, 90vw);
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 18px 20px;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 6px;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.35);
    outline: none;
  }

  .message {
    margin: 0;
    font-size: 14px;
    line-height: 1.5;
    word-break: break-word;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .btn {
    padding: 6px 14px;
    font-size: 12px;
    font-weight: 500;
    border-radius: 4px;
    border: 1px solid var(--df-color-border);
    background: var(--df-color-background);
    color: var(--df-color-main_text);
    cursor: pointer;
  }

  .btn:hover:not(:disabled) {
    background: var(--df-hover);
    border-color: var(--df-color-focus_border);
  }

  .btn:focus-visible {
    outline: 2px solid var(--df-color-focus_border);
    outline-offset: 1px;
  }

  .btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .btn-save {
    background: var(--df-accent-soft);
    color: var(--df-color-accent);
    border-color: var(--df-color-accent);
  }

  .btn-discard {
    background: var(--df-error-soft);
    color: var(--df-status-error);
    border-color: var(--df-status-error);
  }
</style>
