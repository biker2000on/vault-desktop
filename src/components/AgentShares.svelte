<script lang="ts">
  import { Search } from '@lucide/svelte'
  import { s, store } from '../lib/store.svelte'
  import { live, type AgentAsk, type AgentItem, type AgentSide, type AgentState } from '../lib/live'
  import { within } from '../lib/places'
  let { g }: { g: AgentState } = $props()
  let busy = $state(false), error = $state(''), q = $state(''), only = $state<'' | AgentAsk>(''), marked = $state<string[]>([]), sure = $state<AgentSide[] | null>(null)
  const HOW: Record<AgentAsk, string> = { hello: 'Ask, with Windows Hello', click: 'Ask, one click', quiet: "Don't ask" }
  const key = (x: AgentSide) => `${x.kind} ${x.acc}:${x.place}`
  const side = ({ acc, kind, place }: AgentSide): AgentSide => ({ acc, kind, place })
  type Row = AgentItem & AgentSide & { id: string; name: string; user: string; path: string; always: number }
  /** What is shared, each with the items it brings along. An item is listed once, under the share closest to it. */
  const groups = $derived.by(() => {
    const tops = g.places.filter((x) => x.kind !== 'item').map((x) => ({ x, at: store.placeById.get(`${x.acc}:${x.place}`), rows: [] as Row[] }))
    const single: Row[] = []
    for (const i of g.items) {
      const it = store.itemById.get(`${i.acc}:${i.item}`)
      if (!it) continue
      const at = [it.folder, ...it.cols].map((p) => (p ? store.placeById.get(p) : undefined)).filter((p) => !!p)
      const top = tops.filter((t) => t.at && at.some((p) => p.kind === t.at!.kind && p.owner === t.at!.owner && within(p.path, t.at!.path))).sort((a, b) => b.at!.path.length - a.at!.path.length)[0]
      const always = g.rules.filter((r) => r.keys.some((k) => k.acc === i.acc && k.item === i.item)).length
      const row: Row = { ...i, kind: 'item', place: i.item, id: it.id, name: it.name || 'Untitled', user: it.data.username ?? '', path: at[0]?.path ?? 'No folder', always }
      ;(top?.rows ?? single).push(row)
    }
    // a single item whose vault is locked, or that is gone
    const lost = g.places.filter((x) => x.kind === 'item' && !g.items.some((i) => i.acc === x.acc && i.item === x.place))
    for (const l of [single, ...tops.map((t) => t.rows)]) l.sort((a, b) => a.name.localeCompare(b.name))
    return { tops, single, lost }
  })
  const fits = (r: Row) => (!only || (r.usable && r.ask === only)) && `${r.name} ${r.user} ${r.path}`.toLowerCase().includes(q.trim().toLowerCase())
  const narrowed = $derived(!!q.trim() || !!only)
  const shown = $derived([...groups.tops.map((t) => ({ x: t.x as (typeof t.x) | null, rows: t.rows.filter(fits), all: t.rows })), { x: null, rows: groups.single.filter(fits), all: groups.single }].filter((t) => t.rows.length || (t.x && !narrowed)))
  const can = $derived(shown.flatMap((t) => [...(t.x?.ask && !narrowed ? [key(t.x)] : []), ...t.rows.filter((r) => r.usable).map(key)]))
  const on = $derived(marked.filter((k) => can.includes(k)))
  const count = $derived(shown.flatMap((t) => t.rows).filter((r) => on.includes(key(r))).length)
  const folders = $derived(shown.filter((t) => t.x && on.includes(key(t.x))).length)
  const picked = $derived([folders && s(folders, 'folder'), count && s(count, 'item')].filter(Boolean).join(', '))
  function mark(keys: string[], yes: boolean) { marked = yes ? [...new Set([...marked, ...keys])] : marked.filter((k) => !keys.includes(k)); sure = null }
  /** A whole folder is changed as one. Inside it, only items with a choice of their own have to be named. */
  const targets = $derived(shown.flatMap((t) => { const whole = !!t.x && on.includes(key(t.x)); return [...(whole ? [side(t.x!)] : []), ...t.rows.filter((r) => on.includes(key(r)) && (!whole || r.own)).map(side)] }))
  const listed = (x: AgentSide) => g.places.some((p) => key(p) === key(x))
  const gone = $derived(targets.filter(listed))
  const nameOf = (l: AgentSide[]) => l.length > 1 ? 'all of these' : l[0]?.kind === 'item' ? store.itemById.get(`${l[0].acc}:${l[0].place}`)?.name || 'this item' : store.sideName(l[0]).path
  async function act(f: () => Promise<unknown>) { busy = true; error = ''; try { await f(); return true } catch (e) { error = String(e); return false } finally { await store.loadAgents(); busy = false } }
  async function ask(l: AgentSide[], to: AgentAsk) { if (await act(() => live.agentsAsk(l, to))) { sure = null; if (l.length > 1) marked = [] } }
  const want = (l: AgentSide[], to: AgentAsk) => { if (to === 'quiet') sure = l; else { sure = null; void ask(l, to) } }
  /** The list shows what is so, not what was picked, until it is saved. */
  function pick(e: Event & { currentTarget: HTMLSelectElement }, x: AgentSide, now: AgentAsk | null) { const to = e.currentTarget.value as AgentAsk; e.currentTarget.value = now ?? ''; want([side(x)], to) }
  const stop = (l: AgentSide[]) => act(() => live.agentsUnshare(l)).then((ok) => { if (ok && l.length > 1) marked = [] })
</script>

{#snippet how(x: AgentSide, name: string, now: AgentAsk | null)}<select aria-label="How to ask about {name}" value={now ?? ''} disabled={busy || !now} onchange={(e) => pick(e, x, now)}>{#if !now}<option value="">Vault is locked</option>{/if}{#each Object.entries(HOW) as [v, t] (v)}<option value={v}>{t}</option>{/each}</select>{/snippet}

<div class="tools"><label class="find"><Search size={15} /><input type="search" placeholder="Find a shared item" aria-label="Find a shared item" bind:value={q} /></label>
  <select aria-label="Show" bind:value={only}><option value="">All shared items</option><option value="quiet">Only "Don't ask"</option><option value="click">Only "One click"</option><option value="hello">Only "Windows Hello"</option></select></div>
<div class="box">
  <div class="bulk"><label><input type="checkbox" aria-label="Select all shared" checked={can.length > 0 && on.length === can.length} indeterminate={on.length > 0 && on.length < can.length} disabled={!can.length} onchange={(e) => mark(can, e.currentTarget.checked)} /><span>{on.length ? `${picked} selected` : s(g.items.length, 'item')}</span></label>
    {#if on.length}<span class="acts"><button class="btn" disabled={busy} onclick={() => want(targets, 'hello')}>Windows Hello</button><button class="btn" disabled={busy} onclick={() => want(targets, 'click')}>One click</button><button class="btn" disabled={busy} onclick={() => want(targets, 'quiet')}>Don't ask</button><button class="btn" disabled={busy || !gone.length} title={gone.length ? undefined : 'These are shared through their folder'} onclick={() => stop(gone)}>Stop sharing</button></span>{/if}</div>
  {#if sure}<div class="note"><p><b>Let agents use {nameOf(sure)} without asking?</b> While the vault is unlocked, any agent on this PC can use these keys in any program and on any website. A mistaken or tricked agent could send one to the wrong place, and you'd only see it in the history.</p><p>Best for keys that are easy to replace. Your other computers with agent access on will stop asking too.</p>
    <div class="end"><button class="btn" onclick={() => (sure = null)}>Keep asking</button><button class="btn primary" disabled={busy} onclick={() => ask(sure!, 'quiet')}>{busy ? 'Confirm in Windows Hello…' : "Don't ask"}</button></div></div>{/if}
  {#if error}<p class="err pad" role="alert">{error}</p>{/if}
  <div class="list">
    {#each shown as t (t.x ? key(t.x) : 'single')}
      {#if t.x}{@const x = t.x}{@const y = store.sideName(x)}{@const keys = [...(x.ask && !narrowed ? [key(x)] : []), ...t.rows.filter((r) => r.usable).map(key)]}{@const n = keys.filter((k) => on.includes(k)).length}
        <div class="row head" data-line={y.line}><input type="checkbox" aria-label="Select {y.path} and what's in it" checked={keys.length > 0 && n === keys.length} indeterminate={n > 0 && n < keys.length} disabled={!keys.length} onchange={(e) => mark(keys, e.currentTarget.checked)} /><span class="disc"></span><span class="tx"><b class="cut">{y.path || (y.locked ? 'Locked' : 'Folder not found')}</b><span class="mut cut">{y.vault}{x.ask ? `, ${s(t.all.length, 'item')}` : ''}</span></span>{@render how(x, y.path, x.ask)}<button class="btn" disabled={busy} aria-label="Stop sharing {y.path}" onclick={() => stop([side(x)])}>Stop sharing</button></div>
      {:else}<div class="row head"><span class="tx"><b>Shared one by one</b></span></div>{/if}
      {#each t.rows as r (r.id)}<div class="row item"><input type="checkbox" aria-label="Select {r.name}" checked={on.includes(key(r))} disabled={!r.usable} onchange={(e) => mark([key(r)], e.currentTarget.checked)} /><span class="tx"><span class="cut">{r.name}</span><span class="mut cut">{[r.user, t.x ? '' : `${store.acc(r.acc)?.name}: ${r.path}`, r.always ? `always allowed for ${s(r.always, 'use')}` : ''].filter(Boolean).join(', ')}</span></span>
        {#if r.usable}{@render how(r, r.name, r.ask)}{:else}<span class="mut why">Agents can't use it, because it asks for your master password or hides its password</span>{/if}{#if !t.x}<button class="btn" disabled={busy} aria-label="Stop sharing {r.name}" onclick={() => stop([side(r)])}>Stop sharing</button>{/if}</div>{/each}
    {/each}
    {#if !narrowed}{#each groups.lost as x (key(x))}{@const y = store.sideName(x)}<div class="row item"><span class="tx"><span class="cut">{y.locked ? 'Locked' : 'Item not found'}</span><span class="mut cut">{y.vault}</span></span><button class="btn" disabled={busy} onclick={() => stop([side(x)])}>Stop sharing</button></div>{/each}{/if}
    {#if narrowed && !shown.length}<p class="mut pad">No shared item fits.</p>{/if}
  </div>
</div>
<style>
  p { max-width: 65ch; } input[type=checkbox] { width: 16px; height: 16px; accent-color: var(--act); flex: none; }
  .tools { display: flex; gap: 8px; } .find { flex: 1; min-width: 0; position: relative; display: flex; align-items: center; } .find :global(svg) { position: absolute; left: 10px; color: var(--mut); pointer-events: none; } .find input { width: 100%; padding-left: 32px; } .tools select, .row select { flex: none; width: auto; }
  .box { border: 1px solid var(--line); border-radius: 6px; overflow: hidden; } .bulk { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 50px; padding: 7px 12px; background: var(--bar); border-bottom: 1px solid var(--line); flex-wrap: wrap; } .bulk label { display: flex; align-items: center; gap: 12px; font-weight: 600; } .acts { display: flex; gap: 6px; flex-wrap: wrap; }
  .list { max-height: 440px; overflow: auto; } .row { display: flex; align-items: center; gap: 12px; min-height: 46px; padding: 4px 12px; } .row + .row { border-top: 1px solid var(--line); } .row .btn { flex: none; } .item { padding-left: 40px; } .tx { display: grid; min-width: 0; flex: 1; } .why { font-size: 13px; max-width: 34ch; }
  .note { display: grid; gap: 8px; padding: 12px; border-radius: 0; border-width: 0 0 1px; } .end { display: flex; justify-content: flex-end; gap: 8px; } .pad { padding: 10px 12px; }
</style>
