<script lang="ts">
  import { Eye, Users, Folder } from '@lucide/svelte'
  import { store, s, type Dest } from '../lib/store.svelte'
  import { cleanPath, leaf } from '../lib/places'
  import Modal from './Modal.svelte'
  let { ids, start }: { ids: string[]; start: Dest | null } = $props()
  // svelte-ignore state_referenced_locally
  let dest = $state<Dest | null>(start), q = $state(''), fresh = $state(''), keep = $state(false)
  const first = $derived(store.itemById.get(ids[0])!)
  const groups = $derived.by(() => {
    const t = q.trim().toLowerCase()
    const accs = [...store.unlocked].sort((a, b) => Number(b.id === first.acc) - Number(a.id === first.acc))
    return accs.filter((a) => store.canWrite(a.id)).flatMap((a) => [{ a, kind: 'folder' as const, owner: a.id, name: `${a.name} folders` }, ...store.orgs.filter((o) => o.acc === a.id).map((o) => ({ a, kind: 'col' as const, owner: o.id, name: `${o.name} collections${store.orgs.some((x) => x.id !== o.id && x.name === o.name) ? ` (${a.name})` : ''}` }))])
      .map((g) => ({ ...g, list: store.paths(g.kind, g.owner).filter((p) => p.path.toLowerCase().includes(t)) })).filter((g) => g.list.length || (!t && g.kind === 'folder'))
  })
  const same = (d: Dest) => dest?.kind === d.kind && dest.owner === d.owner && dest.path === d.path
  const target = $derived<Dest | null>(fresh.trim() ? { kind: 'folder', owner: first.acc, path: cleanPath(fresh) } : dest)
  const eff = $derived(target ? store.effect(ids, target) : null)
  const no = $derived(target ? store.cannot(ids, target, keep) : null)
  // Typing picks the closest match, so Enter can move straight away.
  function pickFirst() {
    const t = q.trim().toLowerCase()
    if (!t) return
    fresh = ''
    const all = groups.flatMap((g) => g.list.filter((p) => !p.readOnly).map((p) => ({ kind: g.kind, owner: g.owner, path: p.path }) as Dest))
    dest = all.find((x) => leaf(x.path).toLowerCase() === t) ?? all.find((x) => leaf(x.path).toLowerCase().startsWith(t)) ?? all[0] ?? null
  }
  const verb = $derived(!eff ? 'Move' : keep && eff.copy.length === ids.length ? 'Copy' : eff.share.length ? 'Share' : 'Move')
  let listEl: HTMLElement
  $effect(() => { listEl.querySelector('.on')?.scrollIntoView({ block: 'center' }) })
  const close = () => (store.dialog = null)
  function enter(e: KeyboardEvent) { if (e.key === 'Enter') { e.preventDefault(); go() } }
  function go() { if (!target || no) return; const x = $state.snapshot(ids), d = target; store.dialog = null; store.move(x, d, keep) }
</script>
<Modal title="Move or share {ids.length === 1 ? first.name : s(ids.length, 'item')}" onclose={close} width={560}>
  <input placeholder="Find a folder or collection" aria-label="Find a folder or collection" bind:value={q} oninput={pickFirst} onkeydown={enter} />
  <div class="list" bind:this={listEl}>
    {#each groups as g}
      <div class="g" data-line={g.a.line}><span class="disc"></span><b>{g.name}</b></div>
      {#if g.kind === 'folder' && !q}{@const d = { kind: 'nofolder', owner: g.owner, path: '' } as Dest}<label class:on={same(d)}><input type="radio" name="dest" checked={same(d)} onchange={() => { dest = d; fresh = '' }} /><Folder size={16} />No folder</label>{/if}
      {#each g.list as p}{@const d = { kind: g.kind, owner: g.owner, path: p.path } as Dest}
        <label class:on={same(d)} class:off={p.readOnly}><input type="radio" name="dest" disabled={p.readOnly} checked={same(d)} onchange={() => { dest = d; fresh = '' }} />{#if g.kind === 'col'}<Users size={16} />{:else}<Folder size={16} />{/if}<span>{p.path.replaceAll('/', ' / ')}</span>{#if p.readOnly}<span class="mut ro"><Eye size={14} />View only</span>{/if}</label>{/each}
    {:else}<p class="mut no">No folder or collection matches.</p>{/each}
  </div>
  <label class="f"><span>Or a new folder in {store.acc(first.acc).name}</span><input bind:value={fresh} onkeydown={enter} placeholder="Home/Garage" /></label>
  {#if eff?.copy.length}<label class="keep"><input type="checkbox" bind:checked={keep} />Keep {eff.copy.length === 1 ? 'the original' : 'the originals'} too</label>{/if}
  {#if no}<p class="err" role="alert">{no}</p>{:else if eff && target}<div class="fx" aria-live="polite">
    {#if eff.file.length}<p>{s(eff.file.length, 'item')} will move to {target.kind === 'nofolder' ? 'No folder' : leaf(target.path)}.</p>{/if}
    {#if eff.share.length}<p><b>{s(eff.share.length, 'personal item')} will belong to {store.org(target.owner).name}.</b> Everyone with access to {leaf(target.path)} will be able to use {eff.share.length === 1 ? 'it' : 'them'}. This can't be undone.</p>{/if}
    {#if eff.copy.length}{@const one = eff.copy.length === 1}{@const where = target.kind === 'col' ? store.org(target.owner).name : store.acc(target.owner).name}
      <p><b>{s(eff.copy.length, 'item')} will be {keep ? 'copied' : 'moved'}</b> to {where}. {keep ? `The original${one ? ' stays' : 's stay'} where ${one ? 'it is' : 'they are'}.` : `Once ${one ? 'the copy is' : 'the copies are'} checked, the original${one ? ' goes' : 's go'} to the trash.`}{target.kind === 'col' ? ` Everyone with access to ${leaf(target.path)} will be able to use ${one ? 'it' : 'them'}.` : ''}</p>
      {#if eff.copy.some((id) => store.itemById.get(id)?.files)}<p>Attached files are left out of the copies.</p>{/if}{/if}
  </div>{/if}
  {#snippet footer()}<button class="btn" onclick={close}>Cancel</button><button class="btn primary" disabled={!target || !!no} onclick={go}>{verb}</button>{/snippet}
</Modal>
<style>
  .list { height: 290px; overflow: auto; border: 1px solid var(--field-line); border-radius: 6px; padding: 4px; } .g { display: flex; align-items: center; gap: 9px; padding: 10px 8px 5px; } .list label { display: flex; align-items: center; gap: 8px; padding: 6px 8px 6px 14px; border-radius: 5px; } .list label:hover { background: var(--row-hover); } .list label.on { background: var(--row); } .off { color: var(--mut); } input[type=radio] { width: 15px; height: 15px; accent-color: var(--act); } .ro { margin-left: auto; display: flex; gap: 5px; align-items: center; font-size: 13px; } .no { padding: 20px; text-align: center; }
  .keep { display: flex; align-items: center; gap: 8px; }
  .fx { background: var(--bar); border-radius: 6px; padding: 11px 13px; display: grid; gap: 6px; }
</style>
