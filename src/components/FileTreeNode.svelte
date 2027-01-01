<script lang="ts">
  import Self from "./FileTreeNode.svelte";

  interface Props {
    entry: DirEntryInfo;
    depth: number;
    refreshToken: number;
    onOpenFile: (path: string) => void;
  }

  let { entry, depth, refreshToken, onOpenFile }: Props = $props();

  let expanded = $state(false);
  let loading = $state(false);
  let children = $state<DirEntryInfo[]>([]);
  let loadedToken = $state(-1);
  let loadError = $state<string | null>(null);

  async function loadChildren() {
    const bridge = window.dosfolio;
    if (!bridge) return;
    loading = true;
    loadError = null;
    try {
      const res = await bridge.listDir(entry.path);
      children = res.entries;
      loadedToken = refreshToken;
    } catch (err) {
      loadError = (err as Error).message;
    } finally {
      loading = false;
    }
  }

  async function handleClick() {
    if (entry.isDir) {
      expanded = !expanded;
      if (expanded && loadedToken !== refreshToken) {
        await loadChildren();
      }
    } else {
      onOpenFile(entry.path);
    }
  }

  // Re-fetch open directories when manual refresh increments refreshToken.
  $effect(() => {
    const token = refreshToken;
    if (entry.isDir && expanded && loadedToken !== token) {
      void loadChildren();
    }
  });
</script>

<div class="tree-node">
  <button
    class={["node-row", entry.isDir ? "is-dir" : "is-file"]}
    style="padding-left: {8 + depth * 12}px;"
    onclick={() => void handleClick()}
    title={entry.path}
  >
    <span class="twist">
      {#if entry.isDir}
        {expanded ? "▾" : "▸"}
      {:else}
        ·
      {/if}
    </span>
    <span class="name">{entry.name}</span>
  </button>

  {#if entry.isDir && expanded}
    {#if loading && children.length === 0}
      <div class="tree-hint" style="padding-left: {22 + depth * 12}px;">Loading...</div>
    {:else if loadError}
      <div class="tree-error" style="padding-left: {22 + depth * 12}px;">{loadError}</div>
    {:else}
      {#each children as child (child.path)}
        <Self entry={child} depth={depth + 1} {refreshToken} {onOpenFile} />
      {/each}
    {/if}
  {/if}
</div>

<style>
  .node-row {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    font-size: 12px;
    padding: 3px 8px;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
  }

  .node-row:hover {
    background: var(--df-hover);
  }

  .is-dir .name {
    font-weight: 500;
  }

  .twist {
    width: 12px;
    text-align: center;
    flex-shrink: 0;
    opacity: 0.7;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tree-hint {
    font-size: 11px;
    opacity: 0.6;
    padding: 2px 8px;
  }

  .tree-error {
    font-size: 11px;
    color: var(--df-status-error);
    padding: 2px 8px;
  }
</style>
