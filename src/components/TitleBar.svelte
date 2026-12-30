<script lang="ts">
  import { Search, WandSparkles, Lock, RefreshCw, Settings, Minus, Square, X, PanelLeft, Download } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  const native = store.native
  const win = async (f: 'minimize' | 'toggleMaximize' | 'close') => { const { getCurrentWindow } = await import('@tauri-apps/api/window'); await getCurrentWindow()[f]() }
</script>
<header class="shell" data-tauri-drag-region>
  <div class="name" data-tauri-drag-region>
    <button class="icon nav" aria-label="Show places" onclick={() => (store.narrowNav = !store.narrowNav)}><PanelLeft size={18} /></button>
    <img src="/icon.svg" alt="" width="22" height="22" /><b>Vault Desktop</b><span class="demo">{store.saving ? 'Saving…' : store.real ? '' : 'Demo data'}</span>
  </div>
  <button class="search" onclick={() => (store.palette = true)}><Search size={16} /><span class="cut">Search all vaults</span><kbd>Ctrl K</kbd></button>
  <div class="right" data-tauri-drag-region>
    {#if store.update}<button class="new" onclick={() => (store.dialog = { kind: 'update' })}><Download size={15} />Update to {store.update.version}</button>{/if}
    <button class="icon" title="Generator (Ctrl+G)" aria-label="Generator" onclick={() => (store.dialog = { kind: 'generator' })}><WandSparkles size={17} /></button>
    <button class="icon" title="Sync all vaults" aria-label="Sync all vaults" onclick={() => store.sync()}><span class:spin={store.syncing.length}><RefreshCw size={17} /></span></button>
    <button class="icon" title="Lock all vaults (Ctrl+L)" aria-label="Lock all vaults" onclick={() => store.lockAll()}><Lock size={17} /></button>
    <button class="icon" title="Settings (Ctrl+,)" aria-label="Settings" onclick={() => (store.dialog = { kind: 'settings' })}><Settings size={17} /></button>
    {#if native}
      <span class="gap" data-tauri-drag-region></span>
      <button class="icon" aria-label="Minimize" onclick={() => win('minimize')}><Minus size={17} /></button>
      <button class="icon" aria-label="Maximize" onclick={() => win('toggleMaximize')}><Square size={13} /></button>
      <button class="icon close" aria-label="Close window" onclick={() => win('close')}><X size={18} /></button>
    {/if}
  </div>
</header>
<style>
  header { display: flex; align-items: center; gap: 12px; height: 50px; padding: 0 10px 0 16px; background: var(--shell-2); color: var(--shell-fg); }
  .name { flex: 1; min-width: max-content; display: flex; align-items: center; gap: 9px; white-space: nowrap; }
  .name b { font-size: 15px; }
  .name > :not(button) { pointer-events: none; }
  .demo { font-size: 12px; color: var(--shell-mut); }
  .search { display: flex; align-items: center; gap: 9px; flex: 0 1 560px; min-width: 0; height: 34px; padding: 0 12px; border-radius: 6px; background: var(--shell-3); color: #dfe5fb; text-align: left; transition: background .15s; }
  .search:hover { background: #2f4899; }
  .search span { flex: 1; } kbd { font: inherit; font-size: 12px; color: var(--shell-mut); white-space: nowrap; }
  .right { flex: 1; justify-content: flex-end; display: flex; align-items: center; gap: 2px; }
  .new { display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 11px; margin-right: 6px; border-radius: 6px; background: var(--here); color: var(--here-fg); font-size: 13px; font-weight: 650; white-space: nowrap; } .new:hover { background: #fff; }
  .gap { width: 14px; } .icon.close:hover { background: #c4161f; }
  .nav { display: none; }
  .spin { display: grid; animation: spin .9s linear infinite; } @keyframes spin { to { transform: rotate(360deg) } }
  @media (max-width: 900px) { .nav { display: inline-grid; } .name { flex: none; } .right { flex: none; } .name b, .demo { display: none; } }
</style>
