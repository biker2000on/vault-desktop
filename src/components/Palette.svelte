<script lang="ts">
  import { Search, Folder, Users, Lock } from '@lucide/svelte'
  import { store, s } from '../lib/store.svelte'
  import { parseQuery, score } from '../lib/search'
  import type { Item, Place } from '../lib/types'
  import { webUrl } from '../lib/web'
  import TypeIcon from './TypeIcon.svelte'
  import Mark from './Mark.svelte'
  let q = $state(store.resume ?? store.query), at = $state(0)
  let el: HTMLDialogElement, input: HTMLInputElement, box: HTMLElement | undefined = $state()
  $effect(() => { store.resume = null; el.showModal(); input.focus(); input.select() })
  const parsed = $derived(parseQuery(q))
  type Hit = { kind: 'place'; p: Place } | { kind: 'item'; i: Item }
  const items = $derived.by(() => {
    if (parsed.empty) return store.live.filter((i) => i.fav).sort((a, b) => a.name.localeCompare(b.name))
    return store.live.map((i) => ({ i, n: score(store.docs.get(i.id)!, parsed) })).filter((x) => x.n).sort((a, b) => b.n - a.n || a.i.name.localeCompare(b.i.name, undefined, { numeric: true })).map((x) => x.i)
  })
  const places = $derived(parsed.terms.length && !parsed.filters.length ? store.places.filter((p) => !store.accOf(p.kind, p.owner).locked && parsed.terms.every((t) => p.path.toLowerCase().includes(t)) && parsed.terms.some((t) => p.path.toLowerCase().split('/').pop()!.includes(t))).slice(0, 4) : [])
  const hits = $derived<Hit[]>([...places.map((p) => ({ kind: 'place' as const, p })), ...items.slice(0, 60).map((i) => ({ kind: 'item' as const, i }))])
  const cur = $derived(hits[Math.min(at, hits.length - 1)])
  $effect(() => { void q; at = places.length && items.length ? places.length : 0 })
  $effect(() => { box?.querySelector(`[data-n="${at}"]`)?.scrollIntoView({ block: 'nearest' }) })
  const close = () => (store.palette = false)
  const openPlace = (p: Place) => { close(); store.go({ kind: 'place', place: p.kind, owner: p.owner, path: p.path }) }
  const openItem = (i: Item) => { close(); store.showItem(i) }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') { e.preventDefault(); at = Math.min(hits.length - 1, at + 1) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); at = Math.max(0, at - 1) }
    else if (e.ctrlKey && e.key.toLowerCase() === 'o') { e.preventDefault(); if (cur?.kind === 'item') { const i = cur.i; if (i.uris.some(webUrl)) close(); void store.visit(i) } }
    else if (e.key === 'Enter' && cur) {
      e.preventDefault()
      if (cur.kind === 'place') return openPlace(cur.p)
      if (e.shiftKey || cur.i.type !== 'login') return openItem(cur.i)
      const f = e.ctrlKey ? 'username' : e.altKey ? 'totp' : 'password'
      store.copyField(cur.i, f); if (f === 'password' || f === 'totp') close()
    }
  }
  const quote = (t: string) => (t.includes(' ') ? `"${t.toLowerCase()}"` : t.toLowerCase())
  const tips = [...(store.scope.kind === 'place' ? [`in:${quote(store.scope.path)}`] : []), ...(store.unlocked.length > 1 ? store.unlocked.map((a) => `vault:${quote(a.name)}`) : []), 'type:card', 'has:code', 'is:shared', ...(store.agents?.on ? ['agent:yes', 'agent:noask'] : [])]
</script>
<dialog bind:this={el} aria-label="Search all vaults" oncancel={(e) => { e.preventDefault(); close() }} onmousedown={(e) => e.target === el && close()}>
  <div class="find"><Search size={19} /><input bind:this={input} bind:value={q} onkeydown={key} placeholder="Search all vaults" aria-label="Search all vaults" role="combobox" aria-expanded="true" aria-controls="pal" aria-activedescendant={cur ? `pal-${Math.min(at, hits.length - 1)}` : undefined} spellcheck="false" autocomplete="off" /><span class="key">{parsed.empty ? 'Esc' : s(items.length, 'match', 'matches')}</span></div>
  <div class="tips">{#each tips as t}<button onclick={() => { q = (q.trim() + ' ' + t).trim() + ' '; input.focus() }}>{t}</button>{/each}</div>
  <div class="res" id="pal" role="listbox" aria-label="Results" bind:this={box}>
    {#if parsed.empty && items.length}<div class="lab hd" role="presentation">Favorites</div>{/if}
    {#each hits as h, n}
      {#if h.kind === 'place'}
        {@const a = store.accOf(h.p.kind, h.p.owner)}
        <div class="r" class:on={n === at} id="pal-{n}" data-n={n} data-line={a.line} role="option" aria-selected={n === at} tabindex="-1" onclick={() => openPlace(h.p)} onkeydown={() => {}} onmousemove={() => (at = n)}>
          <span class="ty">{#if h.p.kind === 'col'}<Users size={17} />{:else}<Folder size={17} />{/if}</span><b class="cut"><Mark text={h.p.path.replaceAll('/', ' / ')} terms={parsed.terms} /></b><span class="cut mut">{h.p.kind === 'col' ? 'Collection' : 'Folder'}</span><span class="cut mut w"><span class="disc"></span><span class="cut">{h.p.kind === 'col' ? store.org(h.p.owner).name : a.name}</span></span>
        </div>
      {:else}
        {@const d = store.docs.get(h.i.id)!}
        <div class="r" class:on={n === at} id="pal-{n}" data-n={n} data-line={store.acc(h.i.acc).line} role="option" aria-selected={n === at} tabindex="-1" onclick={() => openItem(h.i)} onkeydown={() => {}} onmousemove={() => (at = n)}>
          <span class="ty"><TypeIcon type={h.i.type} /></span><b class="cut"><Mark text={h.i.name} terms={parsed.terms} /></b><span class="cut mut"><Mark text={d.user} terms={parsed.terms} /></span><span class="cut mut w"><span class="disc" title={d.vault}></span><span class="cut"><Mark text={d.paths[0]?.replaceAll('/', ' / ') ?? d.vault} terms={parsed.terms} /></span></span>
        </div>
      {/if}
    {:else}<div class="none"><b>No matches in your unlocked vaults</b><p class="mut">Try fewer words, or remove a filter. Passwords and hidden fields are never searched.</p></div>{/each}
  </div>
  {#each store.lockedAccounts as a}<div class="lk"><Lock size={15} /><span>{a.name} is locked and was not searched.</span><button onclick={() => { close(); store.go({ kind: 'vault', acc: a.id }); store.resume = q }}>Unlock</button></div>{/each}
  <footer class="key">
    {#if cur?.kind === 'item' && cur.i.type === 'login'}<span><b>Enter</b> Copy password</span><span><b>Ctrl+Enter</b> Copy username</span>{#if cur.i.data.totp}<span><b>Alt+Enter</b> Copy code</span>{/if}{#if cur.i.uris.some(webUrl)}<span><b>Ctrl+O</b> Open website</span>{/if}<span><b>Shift+Enter</b> Show item</span>{:else if cur}<span><b>Enter</b> Open</span>{:else}<span><b>Esc</b> Close</span>{/if}
  </footer>
</dialog>
<style>
  dialog { margin: 64px auto auto; width: min(760px, calc(100vw - 24px)); padding: 0; border: 1px solid var(--line); border-radius: 10px; background: var(--bg); color: var(--fg); box-shadow: var(--shadow); overflow: hidden; } dialog::backdrop { background: rgb(8 14 44 / .45); }
  .find { display: flex; align-items: center; gap: 11px; padding: 0 18px; } .find input { border: 0; outline: 0; background: none; font-size: 18px; padding: 16px 0; user-select: text; }
  .tips { display: flex; flex-wrap: wrap; gap: 6px; padding: 0 18px 12px; border-bottom: 1px solid var(--line); } .tips button { padding: 3px 9px; border-radius: 5px; background: var(--bar); border: 1px solid var(--line); font-size: 13px; } .tips button:hover { border-color: var(--mut); }
  .res { max-height: min(440px, 50vh); overflow: auto; padding: 6px; } .hd { padding: 6px 12px; }
  .r { display: grid; grid-template-columns: 22px minmax(0, 1.3fr) minmax(0, 1fr) minmax(0, 1.4fr); gap: 11px; align-items: center; height: 40px; padding: 0 12px; border-radius: 6px; } .r.on { background: var(--row); } .r.on .mut { color: color-mix(in srgb, var(--fg) 82%, var(--row)); } .r b { font-weight: 600; } .ty { color: var(--mut); display: grid; } .w { display: flex; gap: 8px; align-items: center; } .w .disc { width: 12px; height: 12px; border-width: 3px; }
  .none { padding: 36px 24px; text-align: center; display: grid; gap: 6px; }
  .lk { display: flex; gap: 9px; align-items: center; padding: 9px 18px; border-top: 1px solid var(--line); color: var(--mut); } .lk button { color: var(--fg); font-weight: 600; text-decoration: underline; text-underline-offset: 3px; }
  footer { display: flex; flex-wrap: wrap; gap: 4px 20px; padding: 10px 18px; background: var(--bar); border-top: 1px solid var(--line); font-size: 13px !important; } footer b { color: var(--fg); font-weight: 600; margin-right: 3px; }
  @media (max-width: 640px) { .r { grid-template-columns: 22px 1fr 1fr; } .r .mut:not(.w) { display: none; } }
</style>
