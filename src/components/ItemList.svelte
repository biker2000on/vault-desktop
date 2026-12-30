<script lang="ts">
  import { webUrl } from '../lib/web'
  import { Bot, Check, Search, Plus, ArrowDown, ArrowUp, Copy, User, Clock3, Star, Users, X, FolderInput, Trash2, RotateCcw, Archive, ArchiveRestore } from '@lucide/svelte'
  import { store, scopeKey, ago, s, type SortKey, type MenuEntry } from '../lib/store.svelte'
  import { TYPE_LABEL, type Item, type ItemType } from '../lib/types'
  import RouteBar from './RouteBar.svelte'
  import TypeIcon from './TypeIcon.svelte'
  const AGENT = { hello: 'Agents can use this, with Windows Hello', click: 'Agents can use this, with one click', quiet: 'Agents can use this without asking' }
  import Mark from './Mark.svelte'

  let list: HTMLElement
  const name = $derived(store.scopeName(store.scope))
  const isTrash = $derived(store.scope.kind === 'trash')
  const isArchive = $derived(store.scope.kind === 'archive')
  const mixed = $derived(['all', 'fav', 'trash', 'archive'].includes(store.scope.kind))
  const terms = $derived(store.parsed.terms)
  const hasSubs = $derived.by(() => { const c = store.scope; return c.kind === 'place' && store.places.some((p) => p.kind === c.place && p.owner === c.owner && p.path.startsWith(c.path + '/')) })
  const wider = $derived(store.searching && !store.results.length ? store.stops.slice(0, -1).reverse().map((x) => ({ ...x, n: store.countIn(x.scope) })).find((x) => x.n) : undefined)
  const cols: { k: SortKey; l: string }[] = [{ k: 'name', l: 'Name' }, { k: 'user', l: 'Username' }, { k: 'where', l: 'Location' }, { k: 'changed', l: 'Changed' }]
  const moveWord = 'Move or share'
  const writable = $derived(store.unlocked.some((a) => store.canWrite(a.id)))
  const canAdd = $derived.by(() => { const a = store.scopeAcc(store.scope); return a ? store.canWrite(a.id) : writable })
  const editable = $derived(canAdd && ["vault", "place", "org"].includes(store.scope.kind))

  $effect(() => { const id = store.active; if (id) list?.querySelector(`#row-${CSS.escape(id)}`)?.scrollIntoView({ block: 'nearest' }) })
  $effect(() => { scopeKey(store.scope); if (list) list.scrollTop = 0 })

  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') { e.preventDefault(); store.step(1) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); store.step(-1) }
    else if (e.key === 'Enter') {
      e.preventDefault()
      const i = store.results.find((x) => x.id === store.active) ?? store.results[0]
      if (!i) return store.say('No matches, so nothing was copied')
      if (store.active !== i.id) store.pick(i.id)
      if (i.type === 'login' && !i.deleted) store.copyField(i, 'password')
    }
  }
  function listKey(e: KeyboardEvent) {
    key(e)
    if (e.key === 'Home') { e.preventDefault(); store.step(-9999) }
    if (e.key === 'End') { e.preventDefault(); store.step(9999) }
    if (e.ctrlKey && e.key === 'a') { e.preventDefault(); store.sel = store.results.map((i) => i.id) }
    if (e.key === 'Delete' && store.chosen.length) { e.preventDefault(); isTrash ? (store.dialog = { kind: 'purge', ids: store.chosen }) : store.trash(store.chosen) }
    if (e.key === ' ' && store.active) { e.preventDefault(); store.check(store.active) }
    if (e.key === 'F2' && store.current && store.canWrite(store.current.acc)) { e.preventDefault(); store.editItem(store.current) }
  }
  function menu(e: MouseEvent, i: Item) {
    e.preventDefault()
    if (!store.sel.includes(i.id)) store.pick(i.id)
    const ids = store.sel.length ? store.sel : [i.id], one = ids.length === 1
    const agents = ids.filter((x) => { const y = store.itemById.get(x); return !!y && ['login', 'note'].includes(y.type) && !y.reprompt && y.name !== 'Vault Desktop settings' })
    const mergeable = ids.length <= 10 && ids.every((x) => { const y = store.itemById.get(x); return !!y && y.type === 'login' && y.acc === i.acc && y.org === i.org && store.canEdit(y) && !y.archived })
    const entries: MenuEntry[] = isTrash
      ? [{ label: 'Restore', run: () => store.restore(ids) }, { label: 'Delete forever', danger: true, sep: true, run: () => (store.dialog = { kind: 'purge', ids }) }]
      : [
        ...(one && i.type === 'login' ? [{ label: 'Copy password', keys: 'Ctrl+P', run: () => store.copyField(i, 'password') }, { label: 'Copy username', keys: 'Ctrl+U', run: () => store.copyField(i, 'username') }, { label: 'Copy one-time code', keys: 'Ctrl+Shift+C', disabled: !i.data.totp, run: () => store.copyField(i, 'totp') }, { label: 'Open website', keys: 'Ctrl+O', disabled: !i.uris.some(webUrl), run: () => store.visit(i) }] : []),
        ...(one && store.canType(i) ? store.typeEntries(i).filter((e) => !e.disabled).map((e, n) => ({ ...e, sep: !n })) : []),
        ...(one ? [{ label: 'Edit', keys: 'Ctrl+E', sep: i.type === 'login', disabled: !store.canEdit(i), run: () => store.editItem(i) }, { label: 'Show in its folder', run: () => store.showItem(i) }] : []),
        ...(one && store.real && ['login', 'note'].includes(i.type) ? [{ label: 'Use as an MCP key', run: () => (store.dialog = { kind: 'agentSetup', item: i }) }, { label: 'Copy fnox reference', run: () => { void navigator.clipboard.writeText(i.id.slice(i.id.indexOf(':') + 1)); store.say(store.sharedWithAgents(i) ? 'fnox reference copied' : 'fnox reference copied. fnox can use it once you let agents use this item.') } }] : []),
        ...(store.real && agents.length ? [agents.every(store.agentsHaveItem) ? { label: 'Stop sharing with agents', run: () => store.shareItemsWithAgents(agents, false) } : { label: 'Let agents use this'.replace('this', one ? 'this' : 'these'), run: () => store.shareItemsWithAgents(agents.filter((x) => !store.agentsHaveItem(x)), true) }] : []),
        ...(!one && store.real && mergeable ? [{ label: 'Merge…', run: () => (store.dialog = { kind: 'dupes', acc: i.acc, items: ids.map((x) => x.slice(x.indexOf(':') + 1)) }) }] : []),
        { label: moveWord, keys: 'Ctrl+M', run: () => store.askMove(ids) },
        { label: ids.every((x) => store.itemById.get(x)?.fav) ? 'Remove from favorites' : 'Add to favorites', run: () => store.favorite(ids) },
        { label: isArchive ? 'Move out of the archive' : 'Archive', run: () => store.archive(ids, !isArchive) },
        { label: 'Move to trash', keys: 'Del', danger: true, sep: true, run: () => store.trash(ids) },
      ]
    const writes = ['Edit', 'Merge…', 'Delete forever', moveWord, 'Remove from favorites', 'Add to favorites', 'Move to trash', 'Restore', 'Archive', 'Move out of the archive']
    const shown = entries.filter((x) => store.canWrite(i.acc) || !writes.includes(x.label))
    if (shown.length) store.menu = { x: e.clientX, y: e.clientY, entries: shown }
  }
  function ghost(e: DragEvent, i: Item) {
    const ids = store.sel.includes(i.id) ? [...store.sel] : [i.id]
    store.drag = { kind: 'items', ids }
    e.dataTransfer!.effectAllowed = 'move'; e.dataTransfer!.setData('text/plain', i.name)
    const g = document.createElement('div'); g.className = 'drag-ghost'; g.textContent = ids.length > 1 ? s(ids.length, 'item') : i.name
    document.body.append(g); e.dataTransfer!.setDragImage(g, -12, 10); setTimeout(() => g.remove())
  }
</script>

<section aria-label="Items">
  <div class="head">
    <div class="top"><h1 class="cut">{name}</h1><span class="mut num">{s(store.results.length, store.searching ? 'match' : 'item', store.searching ? 'matches' : 'items')}</span>
      {#if !isTrash && !isArchive && store.unlocked.length && canAdd}<button class="btn primary" onclick={() => store.newItem()}><Plus size={16} />New item</button>{/if}</div>
    <RouteBar />
    <div class="tools">
      <div class="find"><Search size={16} />
        <input id="scoped" type="text" spellcheck="false" autocomplete="off" placeholder="Search in {name}" aria-label="Search in {name}" aria-controls="items" bind:value={store.query}
          onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); if (store.query) store.query = ''; else list.focus() } else key(e) }} />
        {#if store.query}<button class="icon" aria-label="Clear search" onclick={() => { store.query = ''; document.getElementById('scoped')?.focus() }}><X size={15} /></button>{:else}<span class="key">Ctrl F</span>{/if}
      </div>
      <select aria-label="Item type" bind:value={store.type}><option value="">All types</option>{#each Object.entries(TYPE_LABEL) as [k, l]}<option value={k as ItemType}>{l}s</option>{/each}</select>
      {#if hasSubs}<label class="deep"><input type="checkbox" bind:checked={store.deep} />Subfolders</label>{/if}
    </div>
    {#if store.lockedAccounts.length && store.searching && store.scope.kind === 'all'}
      <p class="mut note">Not searched: {store.lockedAccounts.map((a) => a.name).join(', ')} (locked)</p>
    {/if}
  </div>
  <div class="grid cols">
    {#if writable && store.results.length}<button class="box all" class:ck={store.allChecked} class:some={store.sel.length} role="checkbox" aria-checked={store.allChecked ? 'true' : store.sel.length ? 'mixed' : 'false'} aria-label="Select all {store.results.length}" title="Select all (Ctrl+A)" onclick={() => store.checkAll()}><i>{#if store.allChecked}<Check size={13} strokeWidth={3} />{/if}</i></button>{:else}<span></span>{/if}{#each cols as c}<button class:on={!store.ranked && store.sort.key === c.k} class="c-{c.k}" aria-label="Sort by {c.l}" onclick={() => { store.sort = store.sort.key === c.k && !store.ranked ? { key: c.k, dir: store.sort.dir === 1 ? -1 : 1 } : { key: c.k, dir: 1 }; store.best = false }}>{c.l}{#if store.ranked}{#if c.k === 'name'}<span class="bm">best match first</span>{/if}{:else if store.sort.key === c.k}{#if store.sort.dir === 1}<ArrowDown size={13} />{:else}<ArrowUp size={13} />{/if}{/if}</button>{/each}
  </div>
  <div class="items" id="items" role="listbox" aria-multiselectable="true" aria-label="Items in {name}" tabindex="0" aria-activedescendant={store.active ? `row-${store.active}` : undefined} bind:this={list} onkeydown={listKey}>
    {#each store.results as i (i.id)}
      {@const d = store.docs.get(i.id)!}
      {@const on = store.chosen.includes(i.id)}
      <div class="grid row" class:on id="row-{i.id}" role="option" aria-selected={on} tabindex="-1" draggable={!i.deleted && store.canWrite(i.acc)} data-line={store.acc(i.acc).line}
        ondragstart={(e) => ghost(e, i)} ondragend={() => (store.drag = null)} oncontextmenu={(e) => menu(e, i)}
        onclick={(e) => { list.focus({ preventScroll: true }); store.pick(i.id, e.ctrlKey || e.metaKey ? 'toggle' : e.shiftKey ? 'range' : 'one') }} ondblclick={() => store.canWrite(i.acc) && store.editItem(i)} onkeydown={() => {}}>
        {#if store.canWrite(i.acc)}{@const ck = store.sel.includes(i.id)}<button class="box" class:ck class:picking={store.sel.length} tabindex="-1" role="checkbox" aria-checked={ck} aria-label="Select {i.name}" onclick={(e) => { e.stopPropagation(); list.focus({ preventScroll: true }); store.check(i.id, e.shiftKey) }} ondblclick={(e) => e.stopPropagation()}><span class="ty"><TypeIcon type={i.type} /></span><i>{#if ck}<Check size={13} strokeWidth={3} />{/if}</i></button>
        {:else}<span class="ty"><TypeIcon type={i.type} /></span>{/if}
        <span class="two"><span class="nm"><span class="cut"><Mark text={i.name || 'Untitled'} {terms} /></span>{#if i.fav}<Star size={13} fill="currentColor" aria-label="Favorite" />{/if}{#if i.org}<Users size={14} aria-label="Shared" />{/if}{#if store.agentAsk.has(i.id)}{@const how = AGENT[store.agentAsk.get(i.id)!]}<span class="bot" role="img" title={how} aria-label={how}><Bot size={14} /></span>{/if}</span>
          <span class="sub mut">{#if mixed}<span class="disc" title={d.vault}></span>{/if}<span class="cut">{store.where(i)}</span></span></span>
        <span class="cut mut"><Mark text={d.user} {terms} /></span>
        <span class="cut mut wh">{#if mixed}<span class="disc" title={d.vault}></span>{/if}<span class="cut"><Mark text={store.where(i)} {terms} /></span></span>
        <span class="mut num c-changed">{ago(i.changed)}</span>
        {#if i.type === 'login' && !i.deleted}<span class="quick">
          <button class="icon" tabindex="-1" title="Copy username" aria-label="Copy username" onclick={(e) => { e.stopPropagation(); store.copyField(i, 'username') }}><User size={16} /></button>
          <button class="icon" tabindex="-1" title="Copy password" aria-label="Copy password" onclick={(e) => { e.stopPropagation(); store.copyField(i, 'password') }}><Copy size={16} /></button>
          {#if i.data.totp}<button class="icon" tabindex="-1" title="Copy one-time code" aria-label="Copy one-time code" onclick={(e) => { e.stopPropagation(); store.copyField(i, 'totp') }}><Clock3 size={16} /></button>{/if}
        </span>{/if}
      </div>
    {:else}
      <div class="empty">
        {#if store.searching}
          <h2>No matches in {name}</h2>
          {#if wider}<p>{s(wider.n, 'match', 'matches')} further up the route.</p><button class="btn primary" onclick={() => store.go(wider.scope, true)}>Search {wider.label}</button>
          {:else}<p>Nothing in any unlocked vault matches. Passwords and hidden fields are never searched.</p><button class="btn" onclick={() => { store.query = ''; store.type = '' }}>Clear search</button>{/if}
        {:else if isTrash}<h2>Trash is empty</h2><p>Items you delete wait here so you can restore them.</p>
        {:else if isArchive}<h2>The archive is empty</h2><p>Archive logins you rarely use. They stay in your vault, but out of your lists, searches and browser filling. Bitwarden needs Premium for this.</p>
        {:else}<h2>{name} is empty</h2><p>{editable ? 'Drag items onto it in the sidebar, or add a new one here.' : 'Items added to it will show up here.'}</p>{#if editable}<button class="btn" onclick={() => store.newItem()}><Plus size={16} />New item</button>{/if}{/if}
      </div>
    {/each}
  </div>
  {#if store.sel.length}
    <div class="bulk" role="toolbar" aria-label="Selected items"><b>{store.sel.length} selected</b>
      {#if isTrash}<button class="btn" onclick={() => store.restore(store.sel)}><RotateCcw size={15} />Restore</button><button class="btn danger" onclick={() => (store.dialog = { kind: 'purge', ids: store.sel })}><Trash2 size={15} />Delete forever</button>
      {:else}<button class="btn primary" title="Ctrl+M" onclick={() => store.askMove(store.sel)}><FolderInput size={15} />{moveWord}</button><button class="btn" onclick={() => store.favorite(store.sel)}><Star size={15} />Favorite</button><button class="btn" onclick={() => store.archive(store.sel, !isArchive)}>{#if isArchive}<ArchiveRestore size={15} />Unarchive{:else}<Archive size={15} />Archive{/if}</button><button class="btn danger" onclick={() => store.trash(store.sel)}><Trash2 size={15} />Trash</button>{/if}
      <button class="icon" aria-label="Clear selection" onclick={() => (store.sel = [])}><X size={16} /></button></div>
  {/if}
</section>

<style>
  .bot { display: inline-flex; flex: none; }
  section { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--bg); position: relative; container-type: inline-size; }
  .head { background: var(--bar); padding: 16px 20px 14px; display: grid; gap: 14px; border-bottom: 1px solid var(--line); }
  .top { display: flex; align-items: baseline; gap: 12px; } h1 { font-size: 25px; letter-spacing: -.01em; } .top .btn { margin-left: auto; align-self: center; }
  .num { font-variant-numeric: tabular-nums; white-space: nowrap; }
  .tools { display: flex; align-items: center; gap: 10px; } .find { position: relative; flex: 1; min-width: 0; display: flex; align-items: center; }
  .find > :global(svg) { position: absolute; left: 10px; color: var(--mut); pointer-events: none; } .find input { padding: 0 62px 0 34px; height: 36px; user-select: text; } .find .key { position: absolute; right: 11px; pointer-events: none; } .find .icon { position: absolute; right: 3px; }
  select { width: auto; height: 36px; } .deep { display: flex; align-items: center; gap: 7px; white-space: nowrap; }
  .note { font-size: 13px; margin-top: -4px; }
  .grid { display: grid; grid-template-columns: 24px minmax(0, 1.35fr) minmax(0, 1fr) minmax(0, 1.1fr) 62px; column-gap: 12px; align-items: center; padding: 0 20px; }
  .bm { font-weight: 400; } .two { min-width: 0; display: grid; } .sub { display: none; }
  .cols { overflow: hidden; height: 32px; border-bottom: 1px solid var(--line); flex: none; scrollbar-gutter: stable; } .cols button { display: flex; align-items: center; gap: 4px; text-align: left; font-size: 13px; font-weight: 600; color: var(--mut); height: 100%; } .cols button:hover, .cols .on { color: var(--fg); }
  .c-changed { justify-content: flex-end; text-align: right; }
  .items { flex: 1; overflow-y: auto; scrollbar-gutter: stable; min-height: 0; } .items:focus-visible { outline-offset: -2px; }
  .row { position: relative; height: var(--row-h); border-bottom: 1px solid var(--line); content-visibility: auto; contain-intrinsic-size: auto var(--row-h); }
  .row:hover { background: var(--row-hover); } .row.on { background: var(--row); }
  .row.on .mut { color: color-mix(in srgb, var(--fg) 82%, var(--row)); }
  .box { display: grid; place-items: center start; height: 100%; width: 34px; margin-right: -10px; } .box > * { grid-area: 1 / 1; } .box i { width: 18px; height: 18px; border: 1.5px solid var(--field-line); border-radius: 4px; background: var(--bg); display: grid; place-items: center; opacity: 0; }
  .row:hover .box i, .box.picking i, .box.all i { opacity: 1; } .row:hover .box .ty, .box.picking .ty { visibility: hidden; } .box.ck i { background: var(--act); border-color: var(--act); color: var(--bg); } .box.all.some:not(.ck) i { background: linear-gradient(var(--act), var(--act)) center / 9px 2px no-repeat var(--bg); }
  .ty { color: var(--mut); display: grid; } .nm { display: flex; align-items: center; gap: 6px; min-width: 0; font-weight: 600; } .nm :global(svg) { color: var(--mut); }
  .wh { display: flex; align-items: center; gap: 7px; } .wh .disc { width: 11px; height: 11px; border-width: 3px; }
  .quick { position: absolute; right: 12px; top: 0; bottom: 0; display: none; align-items: center; padding-left: 8px; background: inherit; } .row:hover .quick { display: flex; } .quick .icon { color: var(--fg); }
  .empty { padding: 64px 32px; display: grid; justify-items: center; gap: 10px; text-align: center; } .empty h2 { font-size: 19px; } .empty p { color: var(--mut); max-width: 46ch; } .empty .btn { margin-top: 6px; }
  .bulk { position: absolute; bottom: 16px; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 8px; padding: 8px 8px 8px 16px; background: var(--bg); border: 1px solid var(--field-line); border-radius: 9px; box-shadow: var(--shadow); white-space: nowrap; }
  :global(.drag-ghost) { position: fixed; top: -100px; background: var(--here); color: var(--here-fg); font: 600 14px 'Archivo Variable'; padding: 6px 12px; border-radius: 5px; }
  @container (max-width: 560px) { .tools { flex-wrap: wrap; } .find { flex-basis: 100%; } .grid { grid-template-columns: 24px minmax(0, 1.3fr) minmax(0, 1fr); } .c-where, .wh, .c-changed { display: none !important; } .row { height: calc(var(--row-h) + 14px); } .sub { display: flex; align-items: center; gap: 6px; font-size: 13px; min-width: 0; } .sub .disc { width: 11px; height: 11px; border-width: 3px; } .top .btn { padding: 0 10px; } }
</style>
