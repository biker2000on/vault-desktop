<script lang="ts">
  import { Archive, ChevronRight, Lock, LockOpen, Plus, Star, Trash2, Users, Layers, UserPlus, Eye, Ellipsis, ArrowLeftRight, Send, ShieldCheck } from '@lucide/svelte'
  import { store, scopeKey, ago, type Dest, type MenuEntry } from '../lib/store.svelte'
  import { cleanPath, join, parent, type Node } from '../lib/places'
  import type { Account, Scope } from '../lib/types'

  interface G { key: string; kind: 'place' | 'nofolder' | 'org' | 'edit'; name: string; path: string; owner: string; place: 'folder' | 'col'; count: number; readOnly: boolean; children: G[] }
  interface Row extends G { depth: number; rails: boolean[]; last: boolean; open: boolean }
  const X = (d: number) => 15 + d * 17
  const H = 30

  function rows(a: Account): Row[] {
    if (a.locked || !store.open['v:' + a.id]) return []
    const ed = store.edit
    const editRow = (place: 'folder' | 'col', owner: string, path: string): G[] => ed?.mode === 'new' && ed.place === place && ed.owner === owner && ed.path === path
      ? [{ key: 'edit', kind: 'edit', name: '', path, owner, place, count: 0, readOnly: false, children: [] }] : []
    const conv = (place: 'folder' | 'col', owner: string) => (n: Node): G => {
      const key = `${place}:${owner}:${n.path}`
      return { key, kind: 'place', name: n.name, path: n.path, owner, place, count: store.counts.get(key) ?? 0, readOnly: n.readOnly, children: [...editRow(place, owner, n.path), ...n.children.map(conv(place, owner))] }
    }
    const top: G[] = [
      ...editRow('folder', a.id, ''), ...store.tree('folder', a.id).map(conv('folder', a.id)),
      { key: 'nofolder:' + a.id, kind: 'nofolder', name: 'No folder', path: '', owner: a.id, place: 'folder', count: store.counts.get('nofolder:' + a.id) ?? 0, readOnly: false, children: [] },
      ...store.orgs.filter((o) => o.acc === a.id).map((o): G => ({ key: 'org:' + o.id, kind: 'org', name: o.name, path: '', owner: o.id, place: 'col', count: store.counts.get('org:' + o.id) ?? 0, readOnly: false, children: [...editRow('col', o.id, ''), ...store.tree('col', o.id).map(conv('col', o.id))] })),
    ]
    const out: Row[] = []
    const walk = (gs: G[], depth: number, rails: boolean[]) => gs.forEach((g, n) => {
      const last = n === gs.length - 1
      const open = g.children.length > 0 && (g.kind === 'org' ? store.open[g.key] !== false : !!store.open[g.key])
      out.push({ ...g, depth, rails, last, open })
      if (open) walk(g.children, depth + 1, [...rails, !last])
    })
    walk(top, 1, [])
    return out
  }
  const here = $derived(scopeKey(store.scope))
  const scopeOf = (r: G): Scope => r.kind === 'org' ? { kind: 'org', org: r.owner } : r.kind === 'nofolder' ? { kind: 'nofolder', acc: r.owner } : { kind: 'place', place: r.place, owner: r.owner, path: r.path }
  const isHere = (r: G) => here === scopeKey(scopeOf(r))

  let over = $state('')
  let err = $state('')
  let tree: HTMLElement
  let hoverTimer = 0
  const destOf = (r: G): Dest => ({ kind: r.kind === 'nofolder' ? 'nofolder' : r.place, owner: r.owner, path: r.path })
  function dragOver(e: DragEvent, key: string, d: Dest, expand?: string) {
    if (over !== key) { over = key; clearTimeout(hoverTimer); if (expand) hoverTimer = window.setTimeout(() => (store.open[expand] = true), 650) }
    if (store.canDrop(d)) e.preventDefault()
  }
  function drop(e: DragEvent, d: Dest) { e.preventDefault(); over = ''; clearTimeout(hoverTimer); store.drop(d) }

  function move(e: KeyboardEvent, el: HTMLElement) {
    const all = [...tree.querySelectorAll<HTMLElement>('[role=treeitem]')]
    const go = (n: number) => { e.preventDefault(); all[Math.max(0, Math.min(all.length - 1, n))]?.focus() }
    const n = all.indexOf(el)
    if (e.key === 'ArrowDown') go(n + 1)
    else if (e.key === 'ArrowUp') go(n - 1)
    else if (e.key === 'Home') go(0)
    else if (e.key === 'End') go(all.length - 1)
  }
  function rowKey(e: KeyboardEvent, r: Row) {
    if (e.target !== e.currentTarget) return
    const el = e.currentTarget as HTMLElement
    move(e, el)
    const shape = r.kind === 'place' && store.canAlter(r.place, r.owner, r.path)
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); store.go(scopeOf(r)) }
    else if (e.key === 'ArrowRight' && r.children.length) { e.preventDefault(); store.open[r.key] = true }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); if (r.open) store.open[r.key] = false; else { let p = el.previousElementSibling as HTMLElement | null; while (p && Number(p.getAttribute('aria-level')) >= r.depth + 1) p = p.previousElementSibling as HTMLElement | null; p?.focus() } }
    else if (e.key === 'F2' && shape) { e.preventDefault(); store.edit = { mode: 'rename', place: r.place, owner: r.owner, path: r.path } }
    else if (e.key === 'Delete' && shape) { e.preventDefault(); e.stopPropagation(); store.dialog = { kind: 'deletePlace', place: r.place, owner: r.owner, path: r.path } }
    else if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); const b = el.getBoundingClientRect(); menu(b.left + 60, b.bottom, r) }
  }
  const synced = $derived(new Set(store.pairs.flatMap((p) => p.sides.map((x) => `${x.acc}:${x.place}`))))
  const marks = $derived(new Set(synced.size ? store.places.filter((p) => synced.has(p.id)).map((p) => `${p.kind}:${p.owner}:${p.path}`) : []))
  const paired = (r: G) => marks.has(r.key)
  function menu(x: number, y: number, r: G) {
    if (r.kind === 'edit') return
    const shape = store.canShape(r.place, r.owner), alter = r.kind === 'place' && store.canAlter(r.place, r.owner, r.path), word = r.place === 'col' ? 'collection' : 'folder'
    const entries: MenuEntry[] = r.kind === 'nofolder' ? [{ label: 'Open', run: () => store.go(scopeOf(r)) }] : [
      { label: r.kind === 'org' ? `New ${word}` : `New ${word} inside`, run: () => store.startNew(r.place, r.owner, r.path), disabled: !shape },
      ...(r.kind === 'place' ? [
        { label: 'Rename', keys: 'F2', run: () => (store.edit = { mode: 'rename' as const, place: r.place, owner: r.owner, path: r.path }), disabled: !alter },
        { label: `Move to another ${word}`, run: () => (store.dialog = { kind: 'movePlace' as const, place: r.place, owner: r.owner, path: r.path }), disabled: !alter },
        ...(!store.real ? [] : [paired(r) ? { label: 'Folder sync', run: () => (store.dialog = { kind: 'settings' as const, at: 'pairs' }) } : { label: 'Sync with another vault', run: () => store.askPair(r.place, r.owner, r.path), disabled: r.readOnly || !store.canWrite(store.accOf(r.place, r.owner).id) }]),
        ...(!store.real ? [] : [store.agentsHave(r.place, r.owner, r.path) ? { label: 'Stop sharing with agents', run: () => store.shareWithAgents(r.place, r.owner, r.path, false) } : { label: 'Let agents use this', run: () => store.shareWithAgents(r.place, r.owner, r.path, true) }]),
        { label: 'Copy path', run: () => { navigator.clipboard.writeText(r.path); store.say('Path copied') } },
        { label: 'Delete', keys: 'Del', danger: true, sep: true, run: () => (store.dialog = { kind: 'deletePlace' as const, place: r.place, owner: r.owner, path: r.path }), disabled: !alter },
      ] : []),
    ]
    store.menu = { x, y, entries }
  }
  function vaultMenu(x: number, y: number, a: Account) {
    store.menu = { x, y, entries: a.locked ? [
      { label: 'Unlock', run: () => store.go({ kind: 'vault', acc: a.id }) },
      { label: 'Sign out of this vault', danger: true, sep: true, run: () => store.removeAccount(a.id) },
    ] : [
      ...(!store.canWrite(a.id) ? [] : [{ label: 'New folder', run: () => store.startNew('folder', a.id) }]),
      { label: `Sync (${ago(a.synced) === 'now' ? 'synced just now' : `synced ${ago(a.synced)} ago`})`, run: () => store.sync([a.id]) },
      { label: 'Lock this vault', run: () => store.lock(a.id) },
      { label: 'Sign out of this vault', danger: true, sep: true, run: () => store.removeAccount(a.id) },
    ] }
  }
  function finish(value: string, r: G) {
    const ed = store.edit
    if (!ed) return
    const v = cleanPath(value)
    if (!v || (ed.mode === 'rename' && v === r.name)) { store.edit = null; err = ''; return }
    const e = ed.mode === 'new' ? store.createPlace(ed.place, ed.owner, join(ed.path, v)) : store.movePlace(ed.place, ed.owner, ed.path, join(parent(ed.path), v))
    if (e) { err = e; return }
    store.edit = null; err = ''
  }
  const focus = (el: HTMLInputElement) => { el.focus(); el.select() }
</script>

{#snippet editor(r: G, value: string)}
  <input class="name-in" {value} use:focus aria-label={r.place === 'col' ? 'Collection name' : 'Folder name'} aria-invalid={!!err}
    onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') { e.preventDefault(); finish(e.currentTarget.value, r) } if (e.key === 'Escape') { store.edit = null; err = '' } }}
    onblur={(e) => { if (store.edit && !store.dialog) { if (err) { store.edit = null; err = '' } else finish(e.currentTarget.value, r) } }} />
{/snippet}

<nav class="shell" class:show={store.narrowNav} aria-label="Places">
  <div class="tree" role="tree" aria-label="Vaults, folders and collections" bind:this={tree}>
    {#each [{ k: 'all', n: 'All vaults', s: { kind: 'all' } as Scope }, { k: 'fav', n: 'Favorites', s: { kind: 'fav' } as Scope }] as q}
      <div class="q" class:here={here === scopeKey(q.s)} role="treeitem" aria-level="1" aria-selected={here === scopeKey(q.s)} tabindex={q.k === 'all' || here === scopeKey(q.s) ? 0 : -1}
        onclick={() => store.go(q.s)} onkeydown={(e) => { move(e, e.currentTarget); if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); store.go(q.s) } }}>
        {#if q.k === 'all'}<Layers size={16} />{:else}<Star size={16} />{/if}<span class="cut">{q.n}</span><small>{store.counts.get(q.k) ?? 0}</small>
      </div>
    {/each}
    {#each store.accounts as a (a.id)}
      {@const vs = { kind: 'vault', acc: a.id } as Scope}
      {@const list = rows(a)}
      {@const d = { kind: 'folder', owner: a.id, path: '' } as Dest}
      <div class="vault" class:here={here === scopeKey(vs)} class:over={over === 'v' + a.id && store.drag?.kind === 'place' && store.canDrop(d)} data-line={a.line} role="treeitem" aria-level="1" aria-expanded={a.locked ? undefined : !!store.open['v:' + a.id]} aria-selected={here === scopeKey(vs)} tabindex={here === scopeKey(vs) ? 0 : -1}
        onclick={() => store.go(vs)} oncontextmenu={(e) => { e.preventDefault(); vaultMenu(e.clientX, e.clientY, a) }}
        ondragover={(e) => store.drag?.kind === 'place' && dragOver(e, 'v' + a.id, d)} ondragleave={() => (over = '')} ondrop={(e) => drop(e, d)}
        onkeydown={(e) => { if (e.target !== e.currentTarget) return; move(e, e.currentTarget); if (e.key === 'Enter') store.go(vs); if (e.key === 'ArrowRight') store.open['v:' + a.id] = true; if (e.key === 'ArrowLeft') store.open['v:' + a.id] = false; if (e.key === 'ContextMenu') { e.preventDefault(); const b = e.currentTarget.getBoundingClientRect(); vaultMenu(b.left + 60, b.bottom, a) } }}>
        <svg width="30" height="44" aria-hidden="true">{#if list.length}<path d="M15 22V44" stroke="var(--sl)" stroke-width="4" />{/if}<circle cx="15" cy="22" r="8" fill={a.locked ? 'var(--shell)' : '#fff'} stroke="var(--sl)" stroke-width="4" /></svg>
        <span class="pill"><span class="who cut"><b class="cut">{a.name}</b><small class="cut">{a.locked ? 'Locked' : a.email}</small></span>
          {#if a.locked}<Lock size={15} />{:else}
            {#if store.canWrite(a.id)}<button class="icon" tabindex="-1" title="New folder" aria-label="New folder in {a.name}" onclick={(e) => { e.stopPropagation(); store.startNew('folder', a.id) }}><Plus size={16} /></button>{/if}
            <button class="icon" tabindex="-1" title="Vault options" aria-label="Options for {a.name}" onclick={(e) => { e.stopPropagation(); const b = e.currentTarget.getBoundingClientRect(); vaultMenu(b.left, b.bottom + 4, a) }}><Ellipsis size={16} /></button>
          {/if}</span>
      </div>
      {#each list as r (r.key)}
        {@const x = X(r.depth)}
        {@const px = X(r.depth - 1)}
        {@const dest = destOf(r)}
        {@const renaming = store.edit?.mode === 'rename' && r.kind === 'place' && store.edit.place === r.place && store.edit.owner === r.owner && store.edit.path === r.path}
        <div class="row" class:here={isHere(r) && r.kind !== 'edit'} class:org={r.kind === 'org'} class:over={over === r.key && store.canDrop(dest)} data-line={a.line}
          role="treeitem" aria-level={r.depth + 1} aria-expanded={r.children.length ? r.open : undefined} aria-selected={isHere(r) && r.kind !== 'edit'} tabindex={isHere(r) && r.kind !== 'edit' ? 0 : -1} title={r.kind === 'place' ? r.path : r.name}
          draggable={r.kind === 'place' && !renaming && store.canShape(r.place, r.owner)}
          ondragstart={(e) => { e.dataTransfer!.effectAllowed = 'move'; e.dataTransfer!.setData('text/plain', r.name); store.drag = { kind: 'place', place: r.place, owner: r.owner, path: r.path } }} ondragend={() => { store.drag = null; over = '' }}
          ondragover={(e) => r.kind !== 'edit' && dragOver(e, r.key, dest, r.children.length ? r.key : undefined)} ondragleave={() => (over = '')} ondrop={(e) => drop(e, dest)}
          onclick={() => r.kind !== 'edit' && store.go(scopeOf(r))} oncontextmenu={(e) => { e.preventDefault(); menu(e.clientX, e.clientY, r) }} onkeydown={(e) => rowKey(e, r)}>
          <svg width={x + 11} height={H} aria-hidden="true" fill="none" stroke="var(--sl)" stroke-width="3">
            {#each r.rails as on, n}{#if on}<path d="M{X(n)} 0V{H}" stroke-width={n ? 3 : 4} />{/if}{/each}
            {#if !r.last}<path d="M{px} 0V{H}" stroke-width={r.depth === 1 ? 4 : 3} />{/if}
            <path d="M{px} 0V7Q{px} 15 {px + 8} 15H{x}" />
            {#if r.open}<path d="M{x} 15V{H}" />{/if}
            {#if r.kind === 'org'}<rect x={x - 6} y="9" width="12" height="12" rx="2" fill={isHere(r) ? 'var(--here)' : '#fff'} />{:else}<circle cx={x} cy="15" r={r.children.length ? 5.5 : 4} fill={isHere(r) && r.kind !== 'edit' ? 'var(--here)' : r.children.length ? '#fff' : 'var(--sl)'} />{/if}
          </svg>
          {#if r.kind === 'edit'}{@render editor(r, '')}{:else if renaming}{@render editor(r, r.name)}{:else}
            <span class="pill">
              {#if r.kind === 'org'}<Users size={15} aria-label="Shared" />{/if}
              <span class="cut nm">{r.name}</span>
              {#if marks.has(r.key)}<ArrowLeftRight size={14} aria-label="Synced with another vault" />{/if}
              {#if r.readOnly}<Eye size={14} aria-label="View only" />{/if}
              <small>{r.count || ''}</small>
              {#if r.children.length}<button class="chev" class:open={r.open} tabindex="-1" aria-label={r.open ? `Collapse ${r.name}` : `Expand ${r.name}`} onclick={(e) => { e.stopPropagation(); store.open[r.key] = !r.open }}><ChevronRight size={16} /></button>{:else}<i></i>{/if}
            </span>
          {/if}
        </div>
        {#if err && (r.kind === 'edit' || renaming)}<div class="badrow" data-line={a.line} style:padding-left="{x + 11}px">{#each [...r.rails, !r.last] as on, n}{#if on}<span style:left="{X(n) - (n ? 1.5 : 2)}px" style:width="{n ? 3 : 4}px"></span>{/if}{/each}<p class="bad" role="alert">{err}</p></div>{/if}
      {/each}
    {/each}
  </div>
  <div class="foot">
    <button onclick={() => (store.dialog = { kind: 'addAccount' })}><UserPlus size={16} />Add account</button>
    {#if store.real && store.unlocked.length}<button onclick={() => (store.dialog = { kind: 'sends' })}><Send size={16} />Send<small>{store.sends.length || ''}</small></button>
    <button onclick={() => (store.dialog = { kind: 'health' })}><ShieldCheck size={16} />Check passwords</button>{/if}
    <button class:here={store.scope.kind === 'archive'} class:over={over === 'archive'} onclick={() => store.go({ kind: 'archive' })}
      ondragover={(e) => { if (store.drag?.kind === 'items') { over = 'archive'; e.preventDefault() } }} ondragleave={() => (over = '')} ondrop={(e) => { e.preventDefault(); over = ''; if (store.drag?.kind === 'items') store.archive(store.drag.ids, true); store.drag = null }}><Archive size={16} />Archive<small>{store.counts.get('archive') || ''}</small></button>
    <button class:here={store.scope.kind === 'trash'} class:over={over === 'trash'} onclick={() => store.go({ kind: 'trash' })}
      ondragover={(e) => { if (store.drag?.kind === 'items') { over = 'trash'; e.preventDefault() } }} ondragleave={() => (over = '')} ondrop={(e) => { e.preventDefault(); over = ''; if (store.drag?.kind === 'items') store.trash(store.drag.ids); store.drag = null }}><Trash2 size={16} />Trash<small>{store.counts.get('trash') || ''}</small></button>
  </div>
</nav>

<style>
  nav { background: var(--shell); color: var(--shell-fg); display: flex; flex-direction: column; min-height: 0; }
  .tree { flex: 1; overflow: auto; padding: 10px 6px 14px 8px; scrollbar-gutter: stable; }
  .q, .foot button { display: flex; align-items: center; gap: 10px; height: 32px; padding: 0 10px 0 7px; border-radius: 6px; color: #e4e9fc; width: 100%; }
  .q .cut { flex: 1; } small { font-size: 12.5px; color: var(--shell-mut); font-variant-numeric: tabular-nums; }
  .q:hover, .foot button:hover { background: var(--shell-3); }
  .vault { display: flex; align-items: center; height: 44px; margin-top: 12px; border-radius: 6px; }
  .pill { flex: 1; min-width: 0; display: flex; align-items: center; gap: 6px; border-radius: 5px; padding: 0 4px 0 7px; height: 28px; transition: background .12s; }
  .vault .pill { height: 42px; gap: 2px; padding-right: 6px; } .who { flex: 1; display: grid; line-height: 1.25; } .who b { font-size: 15px; }
  .vault :global(.icon) { width: 26px; height: 26px; }
  .row { display: flex; align-items: center; height: 30px; border-radius: 6px; }
  .nm { flex: 1; } .org { margin-top: 0; } .org .nm { font-weight: 700; }
  .row:hover .pill, .vault:hover .pill { background: var(--shell-3); }
  .q.here, .foot .here, .row.here .pill, .vault.here .pill { background: var(--here); color: var(--here-fg); font-weight: 650; }
  .here small, .here :global(.icon), .here .chev { color: var(--here-fg) !important; }
  .here :global(.icon:hover) { background: rgb(16 26 69 / .14) !important; }
  .over .pill, .foot .over { background: #fff !important; color: var(--here-fg); } .over small { color: var(--here-fg); }
  .chev, i { width: 20px; height: 24px; display: grid; place-items: center; color: var(--shell-mut); border-radius: 4px; flex: none; }
  .chev :global(svg) { transition: transform .16s cubic-bezier(.2, .8, .2, 1); } .chev.open :global(svg) { transform: rotate(90deg); } .chev:hover { background: rgb(255 255 255 / .16); }
  .name-in { height: 27px; padding: 2px 7px; border-color: var(--here); color: var(--fg); user-select: text; }
  .badrow { position: relative; } .badrow span { position: absolute; top: 0; bottom: 0; background: var(--sl); }
  .bad { color: #ffd0ce; font-size: 13px; padding: 3px 8px 7px; }
  .foot { padding: 8px; border-top: 1px solid var(--shell-line); } .foot small { margin-left: auto; }
  @media (max-width: 900px) { nav { display: none; position: fixed; inset: 50px auto 0 0; width: min(320px, 86vw); z-index: 20; box-shadow: var(--shadow); } nav.show { display: flex; } }
</style>
