<script lang="ts">
  import { Search, Lock, Fingerprint } from '@lucide/svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { parseQuery, score, type Doc } from './lib/search'
  import type { ItemType, Line } from './lib/types'
  import TypeIcon from './components/TypeIcon.svelte'
  import Mark from './components/Mark.svelte'
  interface Brief { id: string; type: ItemType; name: string; username: string | null; uris: string[]; fav: boolean; has: string[]; closed: boolean; place: string | null }
  interface List { open: { id: string; name: string; line: Line; items: Brief[] }[]; shut: { id: string; name: string; hello: boolean }[] }
  let list = $state.raw<List>({ open: [], shut: [] }), q = $state(''), at = $state(0), note = $state(''), busy = $state(false)
  let input: HTMLInputElement, box: HTMLElement
  const prefs = () => { try { return JSON.parse(localStorage.getItem('vault-desktop-prefs') ?? '{}') } catch { return {} } }
  function dress() { const t = prefs().theme ?? 'system'; document.documentElement.dataset.theme = t === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : t }
  async function fresh() { const l = await invoke<List>('quick_list'); if (document.hasFocus()) list = l }
  // it was cleared when it closed; clearing here would swallow what is typed while it opens
  async function shown() { dress(); input.focus(); await fresh() }
  /** Names stay out of a hidden window. */
  function clear() { list = { open: [], shut: [] }; q = ''; at = 0; note = '' }
  addEventListener('blur', () => { if (!busy) clear() })
  // the front can bounce once while the window opens
  addEventListener('focus', () => { if (!busy) void fresh() })
  $effect(() => { dress(); void listen('quick', shown); if (document.hasFocus()) void shown() })
  const parsed = $derived(parseQuery(q))
  type Hit = Brief & { acc: string; vault: string; line: Line; doc: Doc }
  const all = $derived(list.open.flatMap((v) => v.items.map((i): Hit => ({ ...i, acc: v.id, vault: v.name, line: v.line, doc: { id: i.id, type: i.type, name: i.name, user: i.username ?? '', urls: i.uris.join(' '), paths: i.place ? [i.place] : [], vault: v.name, other: '', totp: i.has.includes('totp'), fav: i.fav, shared: false } }))))
  const hits = $derived(parsed.empty ? all.filter((i) => i.fav).sort((a, b) => a.name.localeCompare(b.name)).slice(0, 40) : all.map((i) => ({ i, n: score(i.doc, parsed) })).filter((x) => x.n).sort((a, b) => b.n - a.n || a.i.name.localeCompare(b.i.name)).slice(0, 40).map((x) => x.i))
  const cur = $derived(hits[Math.min(at, hits.length - 1)])
  $effect(() => { void q; at = 0; note = '' })
  $effect(() => { box?.querySelector(`[data-n="${at}"]`)?.scrollIntoView({ block: 'nearest' }) })
  async function act(i: Hit | undefined, what: string) {
    if (!i || busy) return
    if (i.type !== 'login' || i.closed) what = 'show'
    busy = true; note = ''
    const p = prefs()
    try { await invoke('quick_do', { id: i.acc, item: i.id, what, clearAfter: p.clearAfter ?? 30, plain: p.typeAs === 'text' }); clear() } catch (e) { note = String(e) }
    busy = false
  }
  async function unlock(id: string) { busy = true; note = ''; try { await invoke('quick_unlock', { id }); await fresh() } catch (e) { note = String(e) } busy = false; input.focus() }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); clear(); void invoke('quick_hide') }
    else if (e.key === 'ArrowDown') { e.preventDefault(); at = Math.min(hits.length - 1, at + 1) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); at = Math.max(0, at - 1) }
    else if (e.altKey && e.key.toLowerCase() === 't') { e.preventDefault(); void act(cur, 'type:username') }
    else if (e.ctrlKey && e.key.toLowerCase() === 't') { e.preventDefault(); void act(cur, e.shiftKey ? 'type:login' : 'type:password') }
    else if (e.key === 'Enter' && e.target === input) { e.preventDefault(); void act(cur, e.shiftKey ? 'show' : e.ctrlKey ? 'username' : e.altKey ? 'totp' : 'password') }
  }
</script>
<svelte:window onkeydown={key} />
<div class="q">
  <div class="find"><Search size={19} /><input bind:this={input} bind:value={q} placeholder="Search all vaults" aria-label="Search all vaults" role="combobox" aria-expanded="true" aria-controls="hits" aria-activedescendant={cur ? `hit-${Math.min(at, hits.length - 1)}` : undefined} spellcheck="false" autocomplete="off" /></div>
  <div class="res" id="hits" role="listbox" aria-label="Results" bind:this={box}>
    {#each hits as h, n (h.acc + h.id)}
      <div class="r" class:on={n === at} id="hit-{n}" data-n={n} data-line={h.line} role="option" aria-selected={n === at} tabindex="-1" onclick={() => act(h, 'password')} onkeydown={() => {}} onmousemove={() => (at = n)}>
        <span class="ty"><TypeIcon type={h.type} /></span><b class="cut"><Mark text={h.name || 'Untitled'} terms={parsed.terms} /></b><span class="cut mut"><Mark text={h.username ?? ''} terms={parsed.terms} /></span><span class="mut w"><span class="disc" title={h.vault}></span><span class="cut">{h.place?.replaceAll('/', ' / ') ?? h.vault}</span></span>
      </div>
    {:else}<p class="none mut">{!list.open.length ? 'No vault is unlocked.' : parsed.empty ? 'Type a name, username or website.' : 'No matches in your unlocked vaults.'}</p>{/each}
  </div>
  {#if note}<p class="note err" role="alert">{note}</p>{/if}
  {#each list.shut as a (a.id)}<div class="lk"><Lock size={15} /><span>{a.name} is locked.</span>{#if a.hello}<button disabled={busy} onclick={() => unlock(a.id)}><Fingerprint size={15} />Unlock with Windows Hello</button>{/if}</div>{/each}
  <footer class="key">{#if cur && cur.type === 'login' && !cur.closed}<span><b>Enter</b> Copy password</span><span><b>Ctrl+Enter</b> Username</span>{#if cur.has.includes('totp')}<span><b>Alt+Enter</b> Code</span>{/if}<span><b>Ctrl+T</b> Type password</span><span><b>Alt+T</b> Type username</span><span><b>Ctrl+Shift+T</b> Type both</span><span><b>Shift+Enter</b> Show</span>{:else if cur}<span><b>Enter</b> Show in Vault Desktop</span>{:else}<span><b>Esc</b> Close</span>{/if}</footer>
</div>
<style>
  .q { height: 100%; display: flex; flex-direction: column; background: var(--bg); border: 1px solid var(--field-line); }
  .find { display: flex; align-items: center; gap: 11px; padding: 0 18px; border-bottom: 1px solid var(--line); } .find input { border: 0; outline: 0; background: none; font-size: 18px; padding: 16px 0; user-select: text; flex: 1; }
  .res { flex: 1; min-height: 0; overflow: auto; padding: 6px; }
  .r { display: grid; grid-template-columns: 22px minmax(0, 1.3fr) minmax(0, 1fr) minmax(0, 1.2fr); gap: 11px; align-items: center; height: 38px; padding: 0 12px; border-radius: 6px; } .r.on { background: var(--row); } .r.on .mut { color: color-mix(in srgb, var(--fg) 82%, var(--row)); } .r b { font-weight: 600; } .ty { color: var(--mut); display: grid; } .w { display: flex; gap: 8px; align-items: center; min-width: 0; } .w .disc { width: 12px; height: 12px; border-width: 3px; }
  .none { padding: 40px 24px; text-align: center; } .note { padding: 8px 18px; border-top: 1px solid var(--line); }
  .lk { display: flex; gap: 9px; align-items: center; padding: 7px 18px; border-top: 1px solid var(--line); color: var(--mut); } .lk button { display: flex; gap: 6px; align-items: center; color: var(--fg); font-weight: 600; text-decoration: underline; text-underline-offset: 3px; }
  footer { display: flex; flex-wrap: wrap; gap: 3px 16px; padding: 9px 18px; background: var(--bar); border-top: 1px solid var(--line); font-size: 13px !important; } footer b { color: var(--fg); font-weight: 600; margin-right: 3px; }
</style>
