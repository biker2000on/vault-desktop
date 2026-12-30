<script lang="ts">
  import { store, s } from '../lib/store.svelte'
  import { live, type AgentPrompt } from '../lib/live'
  import { within } from '../lib/places'
  import Modal from './Modal.svelte'
  let { p }: { p: AgentPrompt } = $props()
  const moving = $derived(p.kind === 'move')
  const who = $derived(p.who.charAt(0).toUpperCase() + p.who.slice(1))
  let off = $state<number[]>([]), chosen = $state(''), sent = $state(false)
  /** For each key the existing item to use, or -1 for a new one. */
  let from = $state<Record<number, number>>({})
  const source = (n: number) => from[n] ?? p.entries[n].pick ?? -1
  const all = $derived(p.entries.map((_, n) => n)), on = $derived(all.filter((n) => !off.includes(n)))
  const take = $derived(on.filter((n) => source(n) < 0)), reuse = $derived(on.filter((n) => source(n) >= 0))
  const fresh = $derived(take.filter((n) => !p.entries[n].twin || !take.some((m) => m < n && p.entries[m].title === p.entries[n].title)).length)
  const opened = $derived(new Set(reuse.map((n) => p.entries[n].have[source(n)]).filter((h) => !h.shared).map((h) => h.place + '/' + h.name)).size)
  /** The vault has the same value, but it may be another key. */
  const doubt = $derived(moving ? all.filter((n) => p.entries[n].have.length && p.entries[n].pick === null) : [])
  const files = $derived([...new Set(p.entries.map((e) => e.file))].map((f) => ({ f, l: all.filter((n) => p.entries[n].file === f && !doubt.includes(n)) })).filter((x) => x.l.length))
  const count = $derived(new Set(p.entries.map((e) => e.file)).size)
  const subs = $derived(p.entries.some((e) => e.into))
  const homes = $derived.by(() => {
    const tops = (store.agents?.places ?? []).map((x) => store.placeById.get(`${x.acc}:${x.place}`)).filter((x) => !!x)
    return store.places.filter((x) => !x.readOnly && !(subs && x.kind === 'col') && store.canWrite(store.accOf(x.kind, x.owner).id) && tops.some((t) => t.kind === x.kind && t.owner === x.owner && within(x.path, t.path)))
      .map((x) => ({ id: x.id, kind: x.kind, path: x.path, acc: store.accOf(x.kind, x.owner), org: x.kind === 'col' ? store.org(x.owner).name : '' })).sort((a, b) => a.acc.name.localeCompare(b.acc.name) || a.path.localeCompare(b.path))
  })
  const home = $derived(homes.find((h) => h.id === chosen) ?? homes[0])
  const ready = $derived(on.length > 0 && (!moving || !take.length || !!home))
  const toggle = (l: number[], yes: boolean) => (off = yes ? off.filter((n) => !l.includes(n)) : [...new Set([...off, ...l])])
  const deny = () => void live.agentAnswer(p.id, null)
  function go() {
    if (!ready || sent) return
    sent = true
    void live.agentAnswer(p.id, JSON.stringify(moving ? { take, reuse: reuse.map((n) => [n, source(n)]), to: take.length && home ? { acc: home.acc.id, kind: home.kind, place: home.id.slice(home.acc.id.length + 1) } : null } : { take: on, to: null }))
  }
</script>
{#snippet row(n: number, where: boolean)}{@const e = p.entries[n]}
  <div class="one"><label><input type="checkbox" checked={!off.includes(n)} onchange={(x) => toggle([n], x.currentTarget.checked)} /><span class="tx"><b class="cut">{e.name}</b>{#if where}<span class="mut path" title={e.file}>{e.file.split(/[\\/]/).slice(-3).join('\\')}</span>{/if}</span></label>
    {#if moving && !off.includes(n)}<div class="to">{#if e.have.length}<select aria-label="Where {e.name} in {e.file} comes from" value={source(n)} onchange={(x) => (from[n] = Number(x.currentTarget.value))}>{#each e.have as h, m}<option value={m}>Use {h.name || 'Untitled'} in {h.place}</option>{/each}<option value={-1}>Save a new copy</option></select>
      {:else}<span class="mut">{e.twin ? `Same key as ${e.twin}` : e.notes.length ? `New. Also inside the notes of ${e.notes[0]}` : 'New'}</span>{/if}</div>{/if}</div>
{/snippet}
<Modal firm title={moving ? `Move ${s(p.entries.length, 'key')} to your vault?` : `Remove ${s(p.entries.length, 'key')} from ${count === 1 ? 'this file' : `${count} files`}?`} onclose={deny} width={820}>
  {#if moving}
    <p>{who} found {p.entries.length === 1 ? 'this key' : 'these keys'} in {s(count, 'file')}, and sees only the {p.entries.length === 1 ? 'name' : 'names'}. A <b>fnox.toml</b> beside each file will say where its keys are in your vault. The files themselves stay as they are.</p>
    <p class="sum">{[fresh && `${s(fresh, 'new item')} will be saved`, reuse.length && `${s(reuse.length, 'key')} ${reuse.length === 1 ? 'is' : 'are'} in your vault already`, opened && `${s(opened, 'item')} will be shared with agents, with everything in ${opened === 1 ? 'it' : 'them'}`].filter(Boolean).join('. ')}{on.length ? '.' : 'Nothing is selected.'}</p>
  {:else}
    <p>Bitwarden was just checked, and it holds every key listed here. Their lines will be deleted from {count === 1 ? 'the file' : 'the files'}. Everything else in {count === 1 ? 'it' : 'them'} stays.</p>
    <p class="err">No copy is kept. A program that reads its keys from {count === 1 ? 'this file' : 'one of these files'} has to be started through fnox from now on.</p>
  {/if}
  <div class="list">
    {#if doubt.length}<section aria-label="Check these first"><h3>Check these first</h3><p class="mut">Something in your vault has the same value, but it may be another key. Choose it only if it's the same one.</p>{#each doubt as n (n)}{@render row(n, true)}{/each}</section>{/if}
    {#each files as x (x.f)}{@const e = p.entries[x.l[0]]}<section aria-label={x.f}><h3><label><input type="checkbox" aria-label="All keys in {x.f}" checked={x.l.every((n) => !off.includes(n))} indeterminate={x.l.some((n) => off.includes(n)) && !x.l.every((n) => off.includes(n))} onchange={(y) => toggle(x.l, y.currentTarget.checked)} /><span class="path">{x.f}</span></label></h3>
      {#if e.copy || (moving && e.into)}<p class="mut">{[e.copy && 'An old copy', moving && e.into && home && `New items go in ${home.path}/${e.into}`].filter(Boolean).join('. ')}</p>{/if}
      {#each x.l as n (n)}{@render row(n, false)}{/each}</section>{/each}
  </div>
  {#if p.unchecked.length}<p class="mut">{p.unchecked.join(' and ')} {p.unchecked.length > 1 ? 'are' : 'is'} locked, so {moving ? "keys that are already there don't show up" : 'keys that are only there are not on this list'}.</p>{/if}
  {#if moving && take.length}{#if home}<label class="f"><span>{subs ? 'Folder to save in, or to make folders in' : 'Folder to save in'}</span><select value={home.id} onchange={(e) => (chosen = e.currentTarget.value)}>{#each homes as h (h.id)}<option value={h.id}>{h.acc.name}: {h.org ? `${h.org}/` : ''}{h.path}</option>{/each}</select></label>
    {#if home.org}<p class="err">Everyone with access to this collection in {home.org} will be able to see the new items.</p>{/if}
  {:else}<p class="err">No folder that's shared with agents can be changed. Share one first, then try again.</p>{/if}{/if}
  {#snippet footer()}<button class="btn" onclick={deny}>{moving ? "Don't move" : 'Keep the files as they are'}</button><button class="btn {moving ? 'primary' : 'danger'}" disabled={sent || !ready} onclick={go}>{sent ? 'Confirm in Windows Hello…' : moving ? `Move ${s(on.length, 'key')}` : `Remove ${s(on.length, 'key')}`}</button>{/snippet}
</Modal>
<style>
  p { max-width: 75ch; margin: 0; } .sum { font-weight: 600; }
  .list { max-height: min(46vh, 520px); overflow: auto; border-block: 1px solid var(--line); } section { padding: 10px 0; } section + section { border-top: 1px solid var(--line); }
  h3 { margin: 0; font-size: 13px; } h3 label { font-weight: 600; } label { display: flex; align-items: center; gap: 10px; min-width: 0; } .path { overflow-wrap: anywhere; white-space: normal; min-width: 0; } section > .mut { margin: 2px 0 4px 26px; } section[aria-label='Check these first'] > .mut { margin-left: 0; }
  .one { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 12px; align-items: center; min-height: 34px; padding-left: 26px; } section[aria-label='Check these first'] .one { padding-left: 0; } .to { min-width: 0; } .to select { width: 100%; min-width: 0; } .tx { display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; } .f { display: grid; gap: 4px; }
  input[type=checkbox] { width: 16px; height: 16px; accent-color: var(--act); flex: none; }
</style>
