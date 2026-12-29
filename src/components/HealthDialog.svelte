<script lang="ts">
  import { store, s } from '../lib/store.svelte'
  import { live, type At, type Health } from '../lib/live'
  import Modal from './Modal.svelte'
  let r = $state<Health | null>(null), error = $state(''), leaks = $state<(At & { count: number })[] | null>(null), asking = $state(false), leakError = $state('')
  $effect(() => { live.health().then((x) => (r = x), (e) => (error = String(e))) })
  async function ask() { asking = true; leakError = ''; try { leaks = await live.leaks() } catch (e) { leakError = String(e) } asking = false }
  const item = (a: At) => store.itemById.get(`${a.acc}:${a.item}`)
  function show(a: At) { const i = item(a); if (!i) return; store.dialog = null; store.showItem(i) }
  const LOOK = ['Guessed almost at once', 'Easy to guess', 'Could be stronger']
</script>
{#snippet row(a: At, note: string)}{@const i = item(a)}{#if i}<li><button onclick={() => show(a)}><b class="cut">{i.name || 'Untitled'}</b><span class="mut cut">{[i.data.username, store.acc(i.acc).name].filter(Boolean).join(', ')}</span><span class="note">{note}</span></button></li>{/if}{/snippet}
<Modal title="Check passwords" onclose={() => (store.dialog = null)} width={640}>
  {#if error}<p class="err" role="alert">{error}</p>
  {:else if !r}<p aria-live="polite">Checking…</p>
  {:else}
    <p>{s(r.checked, 'password')} checked in your unlocked vaults.{r.skipped ? ` ${s(r.skipped, 'login')} ${r.skipped === 1 ? 'was' : 'were'} skipped, because ${r.skipped === 1 ? 'it asks' : 'they ask'} for the master password again or ${r.skipped === 1 ? 'hides its password' : 'hide their passwords'}.` : ''}{store.lockedAccounts.length ? ` Locked vaults aren't included.` : ''}</p>
    <section><h3>Leaked{leaks ? `: ${leaks.length}` : ''}</h3>
      {#if leaks?.length}<p class="mut">These passwords are in known data breaches. Change them first.</p><ul>{#each leaks as l}{@render row(l, `Seen ${l.count.toLocaleString()} ${l.count === 1 ? 'time' : 'times'}`)}{/each}</ul>
      {:else if leaks}<p class="mut">None of them appear in known data breaches.</p>
      {:else}<p class="mut">This asks Have I Been Pwned. It gets 5 characters of each password's fingerprint, never the password.</p><button class="btn primary" disabled={asking || !r.checked} onclick={ask}>{asking ? 'Checking for leaks…' : 'Check for leaks'}</button>{/if}
      {#if leakError}<p class="err" role="alert">{leakError}</p>{/if}</section>
    <section><h3>Reused: {r.reused.length}</h3>
      {#if r.reused.length}<p class="mut">Each group shares one password. If one website leaks it, the others are open too.</p>{#each r.reused as g}<ul>{#each g as a}{@render row(a, '')}{/each}</ul>{/each}{:else}<p class="mut">No password is used for more than one login.</p>{/if}</section>
    <section><h3>Weak: {r.weak.length}</h3>
      {#if r.weak.length}<ul>{#each r.weak as w}{@render row(w, LOOK[w.score])}{/each}</ul>{:else}<p class="mut">All of them are hard to guess.</p>{/if}</section>
    <section><h3>Saved twice</h3><p class="mut">Finds logins you have more than once, and merges them.</p><button class="btn" onclick={() => (store.dialog = { kind: 'settings', at: 'dupes' })}>Find duplicates</button></section>
    {#if r.open.length}<section><h3>Websites without encryption: {r.open.length}</h3><p class="mut">These are saved with an http address. Change it to https if the website supports it.</p><ul>{#each r.open as a}{@render row(a, '')}{/each}</ul></section>{/if}
  {/if}
</Modal>
<style>
  p { max-width: 65ch; } section { display: grid; gap: 8px; justify-items: start; border-top: 1px solid var(--line); padding-top: 14px; } h3 { font-size: 16px; }
  ul { list-style: none; padding: 0; width: 100%; border: 1px solid var(--line); border-radius: 6px; overflow: hidden; } li + li { border-top: 1px solid var(--line); }
  li button { width: 100%; display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1.4fr) 150px; gap: 12px; padding: 8px 12px; text-align: left; } li button:hover { background: var(--row-hover); } li button:focus-visible { outline-offset: -2px; } .note { font-size: 13px; text-align: right; }
</style>
