<script lang="ts">
  import { untrack } from 'svelte'
  import { store } from './lib/store.svelte'
  import TitleBar from './components/TitleBar.svelte'
  import Sidebar from './components/Sidebar.svelte'
  import ItemList from './components/ItemList.svelte'
  import ItemDetail from './components/ItemDetail.svelte'
  import ItemEditor from './components/ItemEditor.svelte'
  import Unlock from './components/Unlock.svelte'
  import Palette from './components/Palette.svelte'
  import Dialogs from './components/Dialogs.svelte'
  import PasskeyPrompt from './components/PasskeyPrompt.svelte'
  import AgentPrompt from './components/AgentPrompt.svelte'
  import ContextMenu from './components/ContextMenu.svelte'

  const dark = matchMedia('(prefers-color-scheme: dark)')
  let sysDark = $state(dark.matches)
  dark.addEventListener('change', (e) => (sysDark = e.matches))
  $effect(() => {
    const r = document.documentElement
    r.dataset.theme = store.prefs.theme === 'system' ? (sysDark ? 'dark' : 'light') : store.prefs.theme
    r.toggleAttribute('data-compact', store.prefs.compact)
  })
  store.boot()
  const allLocked = $derived(!store.unlocked.length && !store.scopeAcc(store.scope))
  const lockedHere = $derived.by(() => { const a = store.scopeAcc(store.scope); return a?.locked ? a : null })

  $effect(() => { const id = store.active; untrack(() => store.moved(id)) })

  // Lock when idle.
  let last = Date.now()
  const touch = () => (last = Date.now())
  $effect(() => { if (store.used) touch() })
  $effect(() => { const t = setInterval(() => { const m = store.prefs.lockAfter; if (m && store.unlocked.length && Date.now() - last > m * 60000) store.lockAll() }, 5000); return () => clearInterval(t) })

  function key(e: KeyboardEvent) {
    touch()
    const k = e.key.toLowerCase(), c = e.ctrlKey || e.metaKey
    if (store.dialog || store.passkey || store.agent) return
    const typing = (e.target as HTMLElement).matches?.('input, textarea, select')
    const run = (f: () => void) => { e.preventDefault(); f() }
    const el = e.target as HTMLElement, writing = el.isContentEditable || el.matches?.('textarea, select, input:not([type=checkbox], [type=radio])')
    if (e.key === '?' && !c && !e.altKey && !writing && !store.palette) return run(() => (store.dialog = { kind: 'shortcuts' }))
    if (c && k === ',') return run(() => { store.palette = false; store.dialog = { kind: 'settings' } })
    if (c && k === 'k') return run(() => (store.palette = !store.palette))
    if (store.palette) return
    if (c && k === 'g') return run(() => (store.dialog = { kind: 'generator' }))
    if (c && k === 'l') return run(() => store.lockAll())
    if (c && k === 'f') return run(() => { if (e.shiftKey) store.go({ kind: 'all' }, true); const i = document.getElementById('scoped') as HTMLInputElement | null; i?.focus(); i?.select() })
    if (e.altKey && k === 'arrowup') return run(() => store.widen())
    if (c && k === 'n') return run(() => store.newItem())
    if (store.draft) { if (c && k === 's') run(() => (document.querySelector('aside form') as HTMLFormElement | null)?.requestSubmit()); else if (k === 'escape') run(() => store.guard(() => {})); return }
    if (c && k === 'z' && !typing) return run(() => store.undo())
    if (c && k === 'p') return run(() => store.copyField(store.current, 'password'))
    if (c && k === 'u') return run(() => store.copyField(store.current, 'username'))
    if (c && e.shiftKey && k === 'c') return run(() => store.copyField(store.current, 'totp'))
    if (c && k === 'o') return run(() => store.visit(store.current))
    if (c && k === 'm') return run(() => store.askMove())
    if (c && k === 'e') return run(() => store.current && store.editItem(store.current))
    if (k === 'escape') { store.sel = []; store.narrowNav = false }
  }
  function drag(e: PointerEvent, which: 'side' | 'detail') {
    const x = e.clientX, from = store.prefs[which], el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    const mv = (m: PointerEvent) => (store.prefs[which] = Math.round(Math.max(which === 'side' ? 220 : 340, Math.min(which === 'side' ? 440 : 620, from + (which === 'side' ? 1 : -1) * (m.clientX - x)))))
    el.addEventListener('pointermove', mv)
    el.addEventListener('pointerup', () => { el.removeEventListener('pointermove', mv); store.savePrefs() }, { once: true })
  }
</script>
<svelte:window onkeydown={key} onpointerdown={touch} />
<div class="app" class:picked={!!store.current || !!store.draft} style="--side:{store.prefs.side}px;--detail:{store.prefs.detail}px">
  <TitleBar />
  <Sidebar />
  <div class="split a" role="presentation" onpointerdown={(e) => drag(e, 'side')}></div>
  {#if lockedHere}<main class="wide">{#key lockedHere.id}<Unlock account={lockedHere} />{/key}</main>
  {:else if !store.booted}<main class="wide"></main>
  {:else if !store.accounts.length}
    <main class="wide"><div class="gate"><h1>Add your first account</h1><p class="mut">Your master password goes only to the tool that opens the vault, and is never saved.</p>
      {#if store.problem}<p class="err" role="alert">{store.problem}</p>{/if}
      <div class="go"><button class="btn primary" disabled={!!store.problem} onclick={() => (store.dialog = { kind: 'addAccount' })}>Add account</button>{#if store.real}<button class="btn" onclick={() => store.setDemo(true)}>Look around with demo data</button>{/if}</div></div></main>
  {:else if allLocked}
    <main class="wide"><div class="gate"><h1>All vaults are locked</h1><p class="mut">Unlock the ones you need. Each vault locks and unlocks on its own.</p>
      <ul>{#each store.accounts as a (a.id)}<li data-line={a.line}><span class="disc"></span><span class="who"><b class="cut">{a.name}</b><span class="mut cut">{a.email}</span></span><button class="btn" aria-label="Unlock {a.name}" onclick={() => store.go({ kind: 'vault', acc: a.id })}>Unlock</button></li>{/each}</ul></div></main>
  {:else}
    <main><ItemList /></main>
    <div class="split b" role="presentation" onpointerdown={(e) => drag(e, 'detail')}></div>
    <aside aria-label="Item details">
      {#if store.draft}{#key store.draft.item.id}<ItemEditor />{/key}
      {:else if store.current}<ItemDetail item={store.current} />
      {:else}<div class="tip"><h2>Select an item</h2><p class="mut">Press Ctrl+K to search every vault, or Ctrl+F to search only the place you're in. Enter copies the password.</p></div>{/if}
    </aside>
  {/if}
</div>
{#if store.menu}{#key store.menu}<ContextMenu />{/key}{/if}
{#if store.palette}<Palette />{/if}
<Dialogs />
{#if store.passkey}{#key store.passkey}<PasskeyPrompt p={store.passkey} />{/key}{:else if store.agent}{#key store.agent.id}<AgentPrompt p={store.agent} />{/key}{/if}
<div class="toasts" aria-live="polite">{#if store.toast}{#key store.toast.id}<div class="toast" popover="manual" {@attach (n: HTMLElement) => n.showPopover()}><span>{store.toast.text}</span>{#if store.toast.undo}<button onclick={() => store.undo()}>Undo</button>{/if}</div>{/key}{/if}</div>
<style>
  .app { height: 100%; display: grid; grid-template: 50px minmax(0, 1fr) / var(--side) minmax(0, 1fr) var(--detail); position: relative; }
  .app > :global(header) { grid-column: 1 / -1; }
  main { min-width: 0; min-height: 0; display: grid; } main.wide { grid-column: 2 / -1; }
  aside { border-left: 1px solid var(--line); overflow: auto; min-width: 0; background: var(--bg); }
  .split { position: absolute; top: 50px; bottom: 0; width: 8px; cursor: col-resize; z-index: 5; touch-action: none; } .a { left: calc(var(--side) - 4px); } .b { right: calc(var(--detail) - 4px); } .split:hover { background: linear-gradient(90deg, transparent 3px, var(--focus) 3px 5px, transparent 5px); }
  .tip { padding: 96px 36px; display: grid; gap: 8px; } .tip h2 { font-size: 19px; }
  .go { display: flex; gap: 8px; margin-top: 10px; }
  .gate { place-self: center; width: min(440px, 100% - 48px); display: grid; gap: 8px; } .gate h1 { font-size: 25px; } .gate ul { list-style: none; padding: 0; margin-top: 12px; border-top: 1px solid var(--line); } .gate li { display: flex; align-items: center; gap: 12px; padding: 12px 0; border-bottom: 1px solid var(--line); } .who { flex: 1; min-width: 0; display: grid; }
  .toast { position: fixed; inset: auto auto 74px 50%; margin: 0; translate: -50% 0; display: flex; gap: 18px; align-items: center; background: var(--shell-2); color: #fff; padding: 11px 16px; border-radius: 8px; box-shadow: var(--shadow); border: 1px solid var(--shell-line); animation: up .22s cubic-bezier(.16, 1, .3, 1); max-width: 90vw; } .toast button { font-weight: 700; color: var(--here); } .toast button:focus-visible { outline-color: var(--here); }
  @keyframes up { from { transform: translateY(12px); clip-path: inset(0 0 100% 0); } }
  @media (max-width: 1120px) and (min-width: 901px) { .app { grid-template-columns: min(var(--side), 250px) minmax(0, 1fr) min(var(--detail), 350px); } .split { display: none; } }
  @media (max-width: 900px) { .app { grid-template-columns: minmax(0, 1fr); } main.wide { grid-column: 1; } .split { display: none; } aside { display: none; } .picked main { display: none; } .picked aside { display: block; border: 0; } }
</style>
