<script lang="ts">
  import { store, ago, s } from '../lib/store.svelte'
  import { live, type Twins } from '../lib/live'
  import Modal from './Modal.svelte'
  import Pane from './Pane.svelte'
  let { acc, items }: { acc?: string; items?: string[] } = $props()
  const Frame = $derived(items ? Modal : Pane)
  let groups = $state<Twins[] | null>(null), error = $state(''), keep = $state<Record<string, string>>({}), bad = $state<Record<string, string>>({}), busy = $state('')
  const id = (g: Twins) => `${g.acc}:${[...g.items].sort().join()}`
  const look = async () => { try { groups = acc && items ? [await live.dupesPicked(acc, items)] : await live.dupes() } catch (e) { error = String(e) } }
  $effect(() => { void look() })
  const kept = (g: Twins) => keep[id(g)] ?? g.items[0]
  async function merge(g: Twins) { const k = kept(g); const e = await store.merge(g.acc, k, g.items.filter((x) => x !== k)); if (e) bad[id(g)] = e; return !e }
  async function one(g: Twins) { busy = id(g); delete bad[busy]; if (await merge(g)) { store.say(`Merged. ${g.items.length === 2 ? 'The other one is' : 'The others are'} in the trash.`); if (items) { store.dialog = null; return } } await look(); busy = '' }
  /** Only groups where nothing has to be decided. */
  const easy = $derived((groups ?? []).filter((g) => g.same && !g.clash && store.canWrite(g.acc) && !keep[id(g)]))
  async function all() { busy = 'all'; let n = 0; for (const g of easy) if (await merge(g)) n++; await look(); busy = ''; store.say(`${s(n, 'group')} merged. The extra copies are in the trash.`) }
</script>
<Frame title={items ? `Merge ${s(items.length, 'login')}` : 'Duplicate logins'} onclose={() => (store.dialog = null)} width={680}>
  {#if error}<p class="err" role="alert">{error}</p>
  {:else if !groups}<p aria-live="polite">Looking…</p>
  {:else if !groups.length}<p>No login is saved twice in your unlocked vaults.{store.lockedAccounts.length ? ' Locked vaults weren\'t checked.' : ''}</p>
  {:else}
    <p>{#if items}Choose which one to keep. Its name stays, and it{:else}{s(groups.length, 'login')} {groups.length === 1 ? 'is' : 'are'} saved more than once, with the same username and website. Choose which one to keep. It{/if} takes over the notes, websites, fields and one-time code of the others, and their passwords go into its history.{#if items}{' '}A different username is added as a field.{/if} Merging is refused where something would be lost. The others go to the trash.</p>
    {#each groups as g (id(g))}{@const a = store.acc(g.acc)}
      <fieldset disabled={!!busy || !store.canWrite(g.acc)} data-line={a.line}><legend><span class="disc"></span>{a.name}<span class="mut">{g.same ? 'same password' : 'different passwords'}</span></legend>
        {#each g.items as x}{@const i = store.itemById.get(`${g.acc}:${x}`)}{#if i}<label class:on={kept(g) === x}><input type="radio" name={id(g)} checked={kept(g) === x} onchange={() => { keep[id(g)] = x; delete bad[id(g)] }} /><span class="tx"><b class="cut">{i.name || 'Untitled'}</b><span class="mut cut">{[i.data.username, store.wherePaths(i)[0] ?? 'No folder', i.passkeys ? 'has a passkey' : ''].filter(Boolean).join(', ')}</span></span><span class="mut">{ago(i.changed)}</span></label>{/if}{/each}
        {#if bad[id(g)] || (g.clash && kept(g) === g.items[0])}<p class="err" role="alert">{bad[id(g)] || g.clash}</p>{/if}
        {#if !store.canWrite(g.acc)}<p class="mut">This vault is read-only through bw.</p>{:else}<button class="btn" class:primary={!!items} disabled={!!g.clash && kept(g) === g.items[0]} onclick={() => one(g)}>{busy === id(g) ? 'Merging…' : 'Merge'}</button>{/if}
      </fieldset>{/each}
  {/if}
  {#snippet footer()}{#if easy.length > 1}<button class="btn" disabled={!!busy} onclick={all}>{busy === 'all' ? 'Merging…' : `Merge ${easy.length} with the same password`}</button>{/if}{#if items}<button class="btn" onclick={() => (store.dialog = null)}>Cancel</button>{/if}{/snippet}
</Frame>
<style>
  p { max-width: 65ch; } fieldset { border: 1px solid var(--line); border-radius: 6px; padding: 6px 8px 10px; margin: 0; display: grid; gap: 4px; min-width: 0; } legend { display: flex; align-items: center; gap: 8px; padding: 0 6px; font-weight: 650; } legend .mut { font-weight: 400; }
  label { display: flex; align-items: center; gap: 11px; padding: 7px 10px; border-radius: 5px; } label:hover { background: var(--row-hover); } label.on { background: var(--row); } .tx { display: grid; flex: 1; min-width: 0; } input[type=radio] { width: 15px; height: 15px; accent-color: var(--act); flex: none; } .btn { justify-self: start; margin: 4px 0 0 6px; } fieldset p { padding: 2px 6px; }
</style>
