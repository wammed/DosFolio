<script lang="ts">
  import { tick } from "svelte";

  interface Props {
    open: boolean;
    workspaceRoot: string | null;
    indexing: boolean;
    indexedCount: number;
    onSelect: (absPath: string) => void;
    onClose: () => void;
  }

  let { open, workspaceRoot, indexing, indexedCount, onSelect, onClose }: Props = $props();

  let inputEl: HTMLInputElement | undefined = $state();
  let query = $state("");
  let hits = $state<FuzzyHit[]>([]);
  let queryMs = $state<number | null>(null);
  let selectedIndex = $state(0);
  let searchSeq = 0;

  function joinPath(root: string, rel: string): string {
    const sep = root.includes("\\") ? "\\" : "/";
    const cleanRoot = root.replace(/[\\/]+$/, "");
    const cleanRel = sep === "\\" ? rel.replace(/\//g, "\\") : rel;
    return `${cleanRoot}${sep}${cleanRel}`;
  }

  async function runQuery(q: string) {
    const bridge = window.dosfolio;
    if (!bridge || !workspaceRoot) {
      hits = [];
      queryMs = null;
      return;
    }
    const seq = ++searchSeq;
    try {
      const res = await bridge.searchFuzzy(q, 50);
      if (seq !== searchSeq) return;
      hits = res.hits;
      queryMs = res.queryMs;
      selectedIndex = 0;
    } catch {
      if (seq !== searchSeq) return;
      hits = [];
      queryMs = null;
    }
  }

  $effect(() => {
    if (open) {
      query = "";
      selectedIndex = 0;
      void tick().then(() => {
        inputEl?.focus();
      });
      void runQuery("");
    }
  });

  function handleKeydown(event: KeyboardEvent) {
    // Do not intercept keys during IME composition (spec §4.5).
    if (event.isComposing) return;

    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (hits.length > 0) {
        selectedIndex = (selectedIndex + 1) % hits.length;
      }
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      if (hits.length > 0) {
        selectedIndex = (selectedIndex - 1 + hits.length) % hits.length;
      }
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const target = hits[selectedIndex];
      if (target && workspaceRoot) {
        onSelect(joinPath(workspaceRoot, target.path));
        onClose();
      }
    }
  }
</script>

{#if open}
  <div
    class="backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
  >
    <div class="modal" role="dialog" aria-modal="true" aria-label="Quick Open">
      <div class="input-row">
        <input
          bind:this={inputEl}
          bind:value={query}
          oninput={() => void runQuery(query)}
          onkeydown={handleKeydown}
          placeholder={workspaceRoot
            ? "Type part of a file name (e.g. app, main.rs)"
            : "Open a workspace folder first"}
          disabled={!workspaceRoot}
        />
      </div>

      <div class="meta-row">
        {#if !workspaceRoot}
          <span>No workspace open</span>
        {:else if indexing}
          <span>Indexing...</span>
        {:else}
          <span>{indexedCount.toLocaleString()} files indexed</span>
        {/if}
        {#if queryMs !== null}
          <span>{queryMs.toFixed(2)}ms</span>
        {/if}
      </div>

      <div class="results">
        {#if workspaceRoot && hits.length === 0}
          <div class="empty">No matching files</div>
        {:else}
          {#each hits as hit, idx (hit.path)}
            <button
              class={["result-row", idx === selectedIndex && "selected"]}
              onclick={() => {
                if (workspaceRoot) {
                  onSelect(joinPath(workspaceRoot, hit.path));
                  onClose();
                }
              }}
              onmouseenter={() => (selectedIndex = idx)}
            >
              <span class="hit-path">{hit.path}</span>
              <span class="hit-score">{hit.score}</span>
            </button>
          {/each}
        {/if}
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
    align-items: flex-start;
    padding-top: 72px;
    z-index: 1000;
  }

  .modal {
    width: min(640px, 90vw);
    max-height: 70vh;
    display: flex;
    flex-direction: column;
    background: var(--df-color-surface_raised);
    color: var(--df-color-main_text);
    border: 1px solid var(--df-color-border);
    border-radius: 6px;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.35);
    overflow: hidden;
  }

  .input-row {
    padding: 8px;
    border-bottom: 1px solid var(--df-color-border);
  }

  .input-row input {
    width: 100%;
    box-sizing: border-box;
    font-size: 14px;
    padding: 6px 10px;
    border: 1px solid var(--df-color-border);
    border-radius: 4px;
    background: var(--df-color-background);
    color: var(--df-color-main_text);
    outline: none;
  }

  .input-row input:focus {
    border-color: var(--df-color-focus_border);
  }

  .meta-row {
    display: flex;
    justify-content: space-between;
    padding: 4px 10px;
    font-size: 11px;
    color: var(--df-color-sub_text);
    border-bottom: 1px solid var(--df-border-subtle);
  }

  .results {
    overflow-y: auto;
    max-height: 50vh;
  }

  .empty {
    padding: 12px;
    font-size: 12px;
    opacity: 0.65;
  }

  .result-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    width: 100%;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    font-size: 12px;
    padding: 6px 12px;
    cursor: pointer;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  }

  .result-row.selected {
    background: var(--df-accent-soft);
  }

  .hit-path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hit-score {
    opacity: 0.5;
    font-size: 11px;
    flex-shrink: 0;
  }
</style>
