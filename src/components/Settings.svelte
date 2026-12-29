<script lang="ts">
  import { tick, untrack, type Component } from 'svelte'
  import { ArrowDownUp, ArrowLeftRight, Bot, Copy, Fingerprint, FlaskConical, Globe, Keyboard, MonitorCog, Palette, Power, Search, SearchX, ShieldCheck, TextCursorInput, Users, X } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { find, type Entry } from '../lib/settings'
  import type { Engine } from '../lib/types'
  import Modal from './Modal.svelte'
  import Pane from './Pane.svelte'
  import StartSetting from './StartSetting.svelte'
  import ShortcutSetting from './ShortcutSetting.svelte'
  import TyperSetting from './TyperSetting.svelte'
  import PasskeySetting from './PasskeySetting.svelte'
  import PairsPane from './PairsPane.svelte'
  import DupesDialog from './DupesDialog.svelte'
  import PortablePane from './PortablePane.svelte'
  import AgentsPane from './AgentsPane.svelte'
  import VmsPane from './VmsPane.svelte'
  import BrowserPane from './BrowserPane.svelte'
  import Shortcuts from './Shortcuts.svelte'
  let { at }: { at?: string } = $props()
  interface Section { id: string; name: string; icon: Component<any>; has: string[]; words?: string; note?: string; show?: boolean }
  const real = store.real, save = () => store.savePrefs()
  const fast = $derived(real ? store.accounts.filter((a) => a.engine === 'rbw') : [])
  /** `has` names each setting as its row does; choosing one in the search finds the row by that name. */
  const groups = $derived.by((): { name: string; list: Section[] }[] => ([
    { name: 'General', list: [
      { id: 'look', name: 'Appearance', icon: Palette, has: ['Theme', 'Compact rows'], words: 'look dark light colour color density' },
      { id: 'startup', name: 'Startup and updates', icon: Power, has: ['Keep running in the tray when closed', 'Start with Windows, in the tray', ...(real ? ['Check GitHub daily for a new version'] : [])], words: 'boot login background version release', show: store.native },
      { id: 'quick', name: 'Quick search and typing', icon: TextCursorInput, has: ['Quick search over any app', 'Type into other apps as', 'Type into VMware machines'], words: 'hotkey global shortcut keyboard paste remote desktop vmware virtual machine vm citrix clickpaste', show: real },
    ] },
    { name: 'Vaults', list: [
      { id: 'security', name: 'Security', icon: ShieldCheck, has: ['Clear clipboard after', 'Lock all vaults when idle for', ...fast.map((a) => `Unlock ${a.name} with Windows Hello`)], words: 'timeout fingerprint face pin biometric copy password' },
      { id: 'accounts', name: 'Accounts', icon: Users, has: store.accounts.map((a) => `${a.name} opens with`), words: 'rbw bw engine backend read-only', show: real && !!store.accounts.length },
      { id: 'pairs', name: 'Folder sync', icon: ArrowLeftRight, has: [], words: 'pair two vaults copy work', note: store.pairs.length ? `${store.pairs.length}` : '', show: real },
      { id: 'dupes', name: 'Duplicate logins', icon: Copy, has: [], words: 'merge twice double', show: real },
      { id: 'portable', name: 'Import and export', icon: ArrowDownUp, has: [], words: 'backup csv json chrome lastpass 1password keepass file', show: real },
    ] },
    { name: 'Connections', list: [
      { id: 'agents', name: 'Agent access', icon: Bot, has: store.agents?.on ? ['Shared with agents', 'Connect Claude Code', 'Connect fnox'] : [], words: 'claude mcp fnox api key env ai', note: store.agents?.on ? 'On' : '', show: real },
      { id: 'vms', name: 'Virtual machines', icon: MonitorCog, has: store.agents?.on ? ['Add a virtual machine'] : [], words: 'vmware vm guest pair claude fnox', note: store.agents?.on && store.agents.vms.length ? `${store.agents.vms.length}` : '', show: real },
      { id: 'browser', name: 'Browser filling', icon: Globe, has: [], words: 'extension chrome edge brave firefox autofill save', show: real },
      { id: 'passkeys', name: 'Windows passkeys', icon: Fingerprint, has: ['Answer Windows passkey prompts'], words: 'webauthn fido hello', show: real },
    ] },
    { name: 'Help', list: [
      { id: 'keys', name: 'Keyboard shortcuts', icon: Keyboard, has: [], words: 'hotkeys keys' },
      { id: 'demo', name: 'Demo data', icon: FlaskConical, has: [...(store.native ? [real ? 'Try the app with made-up data' : 'You are looking at demo data'] : []), ...(real ? [] : ['Demo changes'])], words: 'sample test reset' },
    ] },
  ] as { name: string; list: Section[] }[]).map((g) => ({ ...g, list: g.list.filter((x) => x.show !== false) })).filter((g) => g.list.length))
  const all = $derived(groups.flatMap((g) => g.list))
  const index = $derived(all.flatMap((x): Entry[] => [{ section: x.id, place: groups.find((g) => g.list.includes(x))!.name, name: x.name, words: x.words ?? '', row: false }, ...x.has.map((name) => ({ section: x.id, place: x.name, name, words: '', row: true }))]))
  let here = $state(untrack(() => at ?? 'look')), q = $state(''), n = $state(0)
  const hits = $derived(find(index, q))
  const pick = $derived(Math.min(n, hits.length - 1))
  let pane: HTMLElement, field: HTMLInputElement, list: HTMLElement
  // something in a section can send the person to another one
  $effect(() => { if (at) here = at })
  $effect(() => { void q; n = 0 })
  $effect(() => { if (real) void store.loadAgents() })
  $effect(() => { list?.querySelector(`#hit-set-${pick}`)?.scrollIntoView({ block: 'nearest' }) })
  async function go(id: string, row = '') {
    here = id
    await tick()
    pane.scrollTop = 0
    pane.querySelectorAll('.found').forEach((x) => x.classList.remove('found'))
    if (!row) return
    // some sections ask the app for their state first
    for (let k = 0; k < 20 && here === id; k++) {
      const name = [...pane.querySelectorAll<HTMLElement>('.set > span:first-child, h3, label.f > span')].find((x) => x.textContent?.trim() === row)
      if (name) {
        const box = name.closest<HTMLElement>('.set, label.f') ?? name
        box.classList.add('found'); box.scrollIntoView({ block: 'center' })
        box.querySelector<HTMLElement>('input:not(:disabled), select, button:not(:disabled)')?.focus()
        return
      }
      await new Promise((r) => setTimeout(r, 60))
    }
  }
  function open(e?: Entry) { if (e) void go(e.section, e.row ? e.name : '') }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && q) { e.preventDefault(); e.stopPropagation(); q = '' }
    else if (!q.trim()) return
    else if (e.key === 'ArrowDown') { e.preventDefault(); n = Math.min(hits.length - 1, pick + 1) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); n = Math.max(0, pick - 1) }
    else if (e.key === 'Enter') { e.preventDefault(); open(hits[pick]) }
  }
  /** Ctrl+F looks here while Settings is open. */
  function finder(e: KeyboardEvent) { if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f') { e.preventDefault(); e.stopPropagation(); field.focus(); field.select() } }
</script>
<svelte:window onkeydowncapture={finder} />
<Modal title="Settings" onclose={() => (store.dialog = null)} width={1040} bare>
  <div class="cols">
    <div class="side">
      <div class="find"><Search size={16} /><input bind:this={field} bind:value={q} onkeydown={key} type="text" placeholder="Search settings" aria-label="Search settings" role="combobox" aria-expanded={!!q.trim()} aria-controls="set-hits" aria-activedescendant={q.trim() && hits.length ? `hit-set-${pick}` : undefined} autocomplete="off" spellcheck="false" />{#if q}<button class="icon" aria-label="Clear search" onclick={() => { q = ''; field.focus() }}><X size={15} /></button>{/if}</div>
      {#if q.trim()}
        <div class="list" id="set-hits" role="listbox" aria-label="Matching settings" bind:this={list}>
          {#each hits as h, k (h.section + h.name)}<div class="hit" class:on={k === pick} id="hit-set-{k}" role="option" tabindex="-1" aria-selected={k === pick} onclick={() => { n = k; open(h) }} onkeydown={() => {}}><b>{h.name}</b><span class="mut">{h.place}</span></div>
          {:else}<p class="none"><SearchX size={18} />No setting matches “{q.trim()}”.</p>{/each}
        </div>
      {:else}
        <nav class="list" aria-label="Settings sections">
          {#each groups as g (g.name)}<h3>{g.name}</h3><ul>{#each g.list as x (x.id)}{@const Icon = x.icon}<li><button class:on={here === x.id} aria-current={here === x.id ? 'page' : undefined} onclick={() => go(x.id)}><Icon size={16} /><span class="cut">{x.name}</span>{#if x.note}<small>{x.note}</small>{/if}</button></li>{/each}</ul>{/each}
        </nav>
      {/if}
    </div>
    <div class="main" bind:this={pane}>
      {#if here === 'look'}<Pane title="Appearance"><div>
        <label class="set"><span>Theme</span><select bind:value={store.prefs.theme} onchange={save}><option value="system">Match Windows</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
        <label class="set"><span>Compact rows</span><input type="checkbox" bind:checked={store.prefs.compact} onchange={save} /></label></div></Pane>
      {:else if here === 'startup'}<Pane title="Startup and updates"><div>
        <label class="set"><span>Keep running in the tray when closed</span><input type="checkbox" bind:checked={store.prefs.tray} onchange={save} /></label>
        <StartSetting />
        {#if real}<label class="set"><span>Check GitHub daily for a new version</span><input type="checkbox" bind:checked={store.prefs.updates} onchange={() => { save(); void store.lookForUpdate() }} /></label>{/if}</div></Pane>
      {:else if here === 'quick'}<Pane title="Quick search and typing"><div>
        <ShortcutSetting />
        <label class="set"><span>Type into other apps as</span><select bind:value={store.prefs.typeAs} onchange={save}><option value="keys">Key presses</option><option value="text">Characters</option></select></label></div>
        <p class="mut">Key presses work in remote desktops, Citrix and virtual machines. Characters suit other keyboard layouts.</p>
        {#if real}<TyperSetting />{/if}</Pane>
      {:else if here === 'security'}<Pane title="Security"><div>
        <label class="set"><span>Clear clipboard after</span><select bind:value={store.prefs.clearAfter} onchange={save}><option value={10}>10 seconds</option><option value={30}>30 seconds</option><option value={60}>1 minute</option><option value={0}>Never</option></select></label>
        <label class="set"><span>Lock all vaults when idle for</span><select bind:value={store.prefs.lockAfter} onchange={save}><option value={5}>5 minutes</option><option value={15}>15 minutes</option><option value={60}>1 hour</option><option value={0}>Never</option></select></label>
        {#each fast as a (a.id)}<label class="set"><span>Unlock {a.name} with Windows Hello</span><input type="checkbox" checked={store.hello.includes(a.id)} onchange={async (e) => { const el = e.currentTarget; if (el.checked) { el.checked = false; store.dialog = { kind: 'hello', acc: a.id } } else { const bad = await store.setHello(a.id, null); if (bad) store.say(bad) } }} /></label>{/each}</div></Pane>
      {:else if here === 'accounts'}<Pane title="Accounts"><div>
        {#each store.accounts as a (a.id)}<label class="set"><span>{a.name} opens with</span><select value={a.engine} onchange={(e) => store.setEngine(a.id, e.currentTarget.value as Engine)}><option value="rbw">rbw: can make changes</option><option value="bw">bw: read-only</option></select></label>{/each}</div></Pane>
      {:else if here === 'pairs'}<PairsPane />
      {:else if here === 'dupes'}<DupesDialog />
      {:else if here === 'portable'}<PortablePane />
      {:else if here === 'agents'}<AgentsPane />
      {:else if here === 'vms'}<VmsPane />
      {:else if here === 'browser'}<BrowserPane />
      {:else if here === 'passkeys'}<Pane title="Windows passkeys"><PasskeySetting /></Pane>
      {:else if here === 'keys'}<Pane title="Keyboard shortcuts"><Shortcuts /></Pane>
      {:else}<Pane title="Demo data"><div>
        {#if store.native}<div class="set"><span>{real ? 'Try the app with made-up data' : 'You are looking at demo data'}</span><button class="btn" onclick={() => store.setDemo(real)}>{real ? 'Open the demo' : 'Go to my vaults'}</button></div>{/if}
        {#if !real}<div class="set"><span>Demo changes</span><button class="btn" onclick={() => store.reset()}>Reset</button></div>{/if}</div></Pane>{/if}
    </div>
  </div>
</Modal>
<style>
  .cols { display: grid; grid-template-columns: 264px minmax(0, 1fr); height: min(660px, calc(100vh - 140px)); }
  .side { display: flex; flex-direction: column; min-height: 0; background: var(--bar); border-right: 1px solid var(--line); }
  .find { position: relative; margin: 14px 12px 6px; color: var(--mut); } .find > :global(svg) { position: absolute; left: 10px; top: 10px; pointer-events: none; } .find input { padding-left: 34px; padding-right: 34px; height: 36px; color: var(--fg); } .find button { position: absolute; right: 3px; top: 3px; }
  .list { overflow: auto; flex: 1; padding: 0 12px 14px; }
  h3 { font-size: 13px; color: var(--mut); padding: 14px 10px 5px; } ul { list-style: none; padding: 0; margin: 0; }
  nav button { display: flex; align-items: center; gap: 10px; width: 100%; height: 34px; padding: 0 10px; border-radius: 6px; text-align: left; } nav button:hover { background: var(--row); } nav button.on { background: var(--here); color: var(--here-fg); font-weight: 650; } nav .cut { flex: 1; } small { font-size: 12px; }
  .hit { display: grid; padding: 7px 10px; border-radius: 6px; margin-top: 2px; } .hit:hover { background: var(--row-hover); } .hit.on { background: var(--row); } .hit b { font-weight: 600; } .hit span { font-size: 13px; }
  .none { display: grid; gap: 8px; justify-items: start; color: var(--mut); padding: 14px 10px; overflow-wrap: anywhere; }
  .main { overflow: auto; padding: 22px 28px 28px; }
  @media (max-width: 860px) { .cols { grid-template-columns: 210px minmax(0, 1fr); } .main { padding: 18px; } }
</style>
