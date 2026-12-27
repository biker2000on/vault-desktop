<script lang="ts">
  import { Folder, Plus, Users } from '@lucide/svelte'
  import { store, s } from '../lib/store.svelte'
  import { live, type PairReport, type PairSide } from '../lib/live'
  import { leaf } from '../lib/places'
  import type { Place } from '../lib/types'
  import Modal from './Modal.svelte'
  let { from }: { from: Place } = $props()
  type To = { acc: string; kind: 'folder' | 'col'; id: string; path: string }
  const raw = (acc: string, id: string) => id.slice(acc.length + 1)
  const acc = $derived(store.accOf(from.kind, from.owner))
  const others = $derived(store.unlocked.filter((a) => a.id !== acc.id && store.canWrite(a.id)))
  const taken = (id: string) => !!store.pairOf(id)
  const same = (a: To, b: To | null) => a.acc === b?.acc && a.id === b.id
  const fresh = (a: string): To => ({ acc: a, kind: 'folder', id: '', path: from.path })
  const groups = $derived(others.flatMap((a) => {
    const at = (p: Place): To => ({ acc: a.id, kind: p.kind, id: p.id, path: p.path }), by = (x: To, y: To) => x.path.localeCompare(y.path)
    const mine = store.siblings('folder', a.id).filter((p) => !taken(p.id)).map(at).sort(by)
    const add = store.siblings('folder', a.id).some((p) => p.path.toLowerCase() === from.path.toLowerCase()) ? [] : [fresh(a.id)]
    return [{ a, name: `${a.name} folders`, list: [...add, ...mine] }, ...store.orgs.filter((o) => o.acc === a.id).map((o) => ({ a, name: `${o.name} collections`, list: store.siblings('col', o.id).filter((p) => !p.readOnly && !taken(p.id)).map(at).sort(by) }))]
  }).filter((g) => g.list.length))
  // A folder with the same name is the likeliest match. Otherwise a new one.
  const all = $derived(groups.flatMap((g) => g.list))
  const guess = $derived(all.find((x) => x.id && x.path.toLowerCase() === from.path.toLowerCase()) ?? all.find((x) => x.id && leaf(x.path).toLowerCase() === leaf(from.path).toLowerCase()) ?? all[0] ?? null)
  let chosen = $state<To | null>(null), look = $state<PairReport | null>(null), bad = $state(''), busy = $state(false)
  const to = $derived(chosen ?? guess)
  const here = $derived<PairSide>({ acc: acc.id, kind: from.kind, place: raw(acc.id, from.id) })
  const there = $derived<PairSide | null>(to && { acc: to.acc, kind: to.kind, place: to.id && raw(to.acc, to.id) })
  const key = $derived(JSON.stringify([here, there]))
  $effect(() => {
    const [a, b] = JSON.parse(key) as [PairSide, PairSide | null]
    let old = false
    look = null; bad = ''
    if (b) live.pairPreview([a, b]).then((r) => { if (!old) look = r }, (e) => { if (!old) bad = String(e) })
    return () => { old = true }
  })
  const close = () => (store.dialog = null)
  const shared = $derived([from, to && { kind: to.kind, path: to.path }].filter((x) => x?.kind === 'col').map((x) => leaf(x!.path)))
  const names = (l: string[]) => l.length > 4 ? `${l.slice(0, 3).join(', ')} and ${l.length - 3} more` : l.join(', ')
  async function start() {
    if (!to || !there || !look) return
    busy = true
    const e = await store.startPair(here, { side: { ...there }, path: to.path })
    busy = false
    if (e) bad = e; else close()
  }
</script>
<Modal title="Sync {leaf(from.path)} with another vault" onclose={close} width={560}>
  {#if !others.length}<p>Unlock the other vault first. It has to be open with rbw, because syncing changes both sides.</p>
  {:else}
    <div class="list" role="radiogroup" aria-label="Folder to sync with">{#each groups as g}
      <div class="h" data-line={g.a.line}><span class="disc"></span><b>{g.name}</b></div>
      {#each g.list as x}<label class:on={same(x, to)}><input type="radio" name="pair" checked={same(x, to)} disabled={busy} onchange={() => (chosen = x)} />{#if !x.id}<Plus size={16} />{:else if x.kind === 'col'}<Users size={16} />{:else}<Folder size={16} />{/if}<span>{x.id ? '' : 'New folder: '}{x.path.replaceAll('/', ' / ')}</span></label>{/each}
    {/each}</div>
    {#if bad}<p class="err" role="alert">{bad}</p>
    {:else if to}<div class="fx" aria-live="polite">
      {#if !look}<p class="mut">Comparing the two folders…</p>
      {:else}
        {#if look.copied[1]}<p><b>{s(look.copied[1], 'item')}</b> will be copied to {store.acc(to.acc).name}.</p>{/if}
        {#if look.copied[0]}<p><b>{s(look.copied[0], 'item')}</b> will be copied to {acc.name}.</p>{/if}
        {#if look.matched}<p>{s(look.matched, 'item')} already {look.matched === 1 ? 'matches' : 'match'}.</p>{/if}
        {#if look.clashes.length}<p><b>{s(look.clashes.length, 'item')} {look.clashes.length === 1 ? 'differs' : 'differ'}</b>, so the newer version will be kept in both vaults: {names(look.clashes)}.</p>{/if}
        {#if look.skipped}<p>{s(look.skipped, 'item')} can't be synced from here and will be left alone.</p>{/if}
        {#if look.files}<p>Attached files are not copied.</p>{/if}
        {#if !look.copied[0] && !look.copied[1] && !look.matched && !look.clashes.length}<p>Nothing to copy yet.</p>{/if}
        {#if shared.length}<p><b>Everyone with access to {shared.join(' and ')} will be able to use these items.</b></p>{/if}
      {/if}</div>{/if}
    <p class="mut">Subfolders are included. From then on, changes in either folder reach the other while both vaults are unlocked. Deleting an item moves its copy to the trash. Moving an item out of the folder stops syncing it and keeps both copies.</p>
  {/if}
  {#snippet footer()}<button class="btn" onclick={close}>Cancel</button><button class="btn primary" disabled={!look || !!bad || busy} onclick={start}>{busy ? 'Starting…' : 'Start syncing'}</button>{/snippet}
</Modal>
<style>
  p { max-width: 65ch; } .list { max-height: 260px; overflow: auto; border: 1px solid var(--field-line); border-radius: 6px; padding: 4px; } .h { display: flex; align-items: center; gap: 9px; padding: 10px 8px 5px; } .list label { display: flex; align-items: center; gap: 8px; padding: 6px 8px 6px 14px; border-radius: 5px; } .list label:hover { background: var(--row-hover); } .list label.on { background: var(--row); } input[type=radio] { width: 15px; height: 15px; accent-color: var(--act); flex: none; }
  .fx { background: var(--bar); border-radius: 6px; padding: 11px 13px; display: grid; gap: 6px; }
</style>
