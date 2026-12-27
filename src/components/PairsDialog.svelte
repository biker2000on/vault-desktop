<script lang="ts">
  import { ArrowLeftRight } from '@lucide/svelte'
  import { ago, store, s } from '../lib/store.svelte'
  import type { Pair } from '../lib/live'
  import Modal from './Modal.svelte'
  let stopping = $state('')
  const since = (p: Pair) => { const t = ago(p.last * 1000); return t === 'now' ? 'just now' : `${t} ago` }
  const status = (p: Pair) => {
    if (store.pairing === p.id) return 'Syncing…'
    const shut = p.sides.map((x) => store.sideName(x)).filter((x) => x.locked).map((x) => x.vault)
    const at = p.last ? `${s(p.items, 'item')} synced, last ${since(p)}.` : 'Not synced yet.'
    return shut.length ? `${at} Paused until ${shut.join(' and ')} ${shut.length === 1 ? 'is' : 'are'} unlocked.` : at
  }
</script>
<Modal title="Folder sync" onclose={() => (store.dialog = null)} width={600}>
  {#if !store.pairs.length}<p>No folders are synced yet. Right-click a folder or collection in the sidebar and choose <b>Sync with another vault</b>.</p>{/if}
  {#each store.pairs as p (p.id)}
    <section>
      <div class="ends">{#each p.sides as x, n}{@const y = store.sideName(x)}{#if n}<ArrowLeftRight size={16} />{/if}<div class="end" data-line={y.line}><span class="disc"></span><span class="tx"><b class="cut">{y.path || (y.locked ? 'Locked' : 'Folder not found')}</b><span class="mut cut">{y.vault}</span></span></div>{/each}</div>
      <p class="mut" aria-live="polite">{status(p)}</p>
      {#if p.problem}<p class="err" role="alert">Last try failed: {p.problem}</p>{/if}
      {#if p.waiting}<div class="wait"><p><b>{s(p.waiting, 'item')} {p.waiting === 1 ? 'was' : 'were'} removed from one folder.</b> {p.waiting === 1 ? 'Its copy is' : 'The copies are'} still in the other. Move {p.waiting === 1 ? 'it' : 'them'} to the trash too?</p><button class="btn danger" disabled={!store.ready(p) || !!store.pairing} onclick={() => store.runPair(p.id, true, true)}>Move {p.waiting === 1 ? 'copy' : 'copies'} to trash</button></div>{/if}
      {#if stopping === p.id}<div class="do"><span>Stop syncing? Both folders keep their items.</span><button class="btn" onclick={() => (stopping = '')}>Cancel</button><button class="btn danger" onclick={() => { stopping = ''; void store.stopPair(p.id) }}>Stop syncing</button></div>
      {:else}<div class="do"><button class="btn" disabled={!store.ready(p) || !!store.pairing} onclick={() => store.runPair(p.id, true)}>Sync now</button><button class="btn" onclick={() => (stopping = p.id)}>Stop syncing</button></div>{/if}
    </section>
  {/each}
</Modal>
<style>
  p { max-width: 65ch; } section { display: grid; gap: 10px; } section + section { border-top: 1px solid var(--line); padding-top: 16px; } .ends { display: grid; grid-template-columns: minmax(0, 1fr) 16px minmax(0, 1fr); gap: 14px; align-items: center; } .end { display: flex; gap: 10px; align-items: center; min-width: 0; } .tx { display: grid; min-width: 0; }
  .do { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; } .wait { background: var(--bar); border-radius: 6px; padding: 12px 13px; display: grid; gap: 10px; justify-items: start; }
</style>
