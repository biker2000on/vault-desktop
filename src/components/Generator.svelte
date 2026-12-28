<script lang="ts">
  import { Copy, RefreshCw } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { DEFAULTS, LENGTH, MIN, PHRASE, password, phrase, shortest, username } from '../lib/generate'
  import Secret from './Secret.svelte'
  import AliasMaker from './AliasMaker.svelte'
  type Kind = 'password' | 'phrase' | 'user'
  /** With `onuse` it fills a field. Without it, the result can be copied. */
  let { kinds = ['password', 'phrase', 'user'], site = '', onuse }: { kinds?: Kind[]; site?: string; onuse?: (v: string) => void } = $props()
  const KEY = 'vault-desktop-generator', NAME = { password: 'Password', phrase: 'Passphrase', user: 'Username' }
  const read = () => { try { return JSON.parse(localStorage.getItem(KEY) ?? '{}') } catch { return {} } }
  const was = read()
  // Only the choices are remembered, never what was made.
  let o = $state({ kind: (was.kind ?? 'password') as Kind, password: { ...DEFAULTS.password, ...was.password }, phrase: { ...DEFAULTS.phrase, ...was.phrase }, user: { ...DEFAULTS.user, ...was.user } })
  const kind = $derived(kinds.includes(o.kind) ? o.kind : kinds[0])
  const mail = $derived((store.scopeAcc(store.scope) ?? store.accounts[0])?.email ?? '')
  let again = $state(0), alias = $state('')
  const isAlias = $derived(kind === 'user' && o.user.kind === 'alias' && store.real)
  const value = $derived.by(() => { void again; return isAlias ? alias : kind === 'password' ? password(o.password) : kind === 'phrase' ? phrase(o.phrase) : username({ ...o.user, email: o.user.email || mail }) })
  const least = $derived(shortest(o.password))
  $effect(() => { if (o.password.length < least) o.password.length = least })
  $effect(() => { const { kind: _, ...rest } = $state.snapshot(o); localStorage.setItem(KEY, JSON.stringify({ ...rest, kind: kinds.length > 1 ? kind : read().kind })) })
  const only = $derived([o.password.lower, o.password.upper, o.password.digits, o.password.symbols].filter(Boolean).length === 1)
</script>
<div class="g" class:boxed={!!onuse}>
  {#if kinds.length > 1}<div class="tabs" role="radiogroup" aria-label="What to generate">{#each kinds as k}<label class:on={kind === k}><input class="vh" type="radio" name="gen-kind" checked={kind === k} onchange={() => (o.kind = k)} />{NAME[k]}</label>{/each}</div>{/if}
  <div class="v"><span class="out" aria-live="polite">{#if value}<Secret {value} />{:else}<span class="mut">{isAlias ? 'Make an alias below.' : o.user.kind === 'plus' ? 'Enter your email address below.' : 'Enter your domain below.'}</span>{/if}</span>{#if !isAlias}<button type="button" class="icon" aria-label="Generate another" title="Generate another" onclick={() => again++}><RefreshCw size={16} /></button>{/if}</div>
  {#if kind === 'password'}
    <label class="len"><span>Length <b>{o.password.length}</b></span><input type="range" min={LENGTH[0]} max={LENGTH[1]} bind:value={o.password.length} /></label>
    <div class="o">{#each [['upper', 'A–Z'], ['lower', 'a–z'], ['digits', '0–9'], ['symbols', '!@#']] as const as [k, l]}<label><input type="checkbox" bind:checked={o.password[k]} disabled={only && o.password[k]} />{l}</label>{/each}<label><input type="checkbox" bind:checked={o.password.clear} />Skip lookalikes</label></div>
    <div class="o">
      <label><input class="n" type="number" min="0" max={MIN} bind:value={o.password.minDigits} disabled={!o.password.digits} />numbers at least</label>
      <label><input class="n" type="number" min="0" max={MIN} bind:value={o.password.minSymbols} disabled={!o.password.symbols} />symbols at least</label></div>
  {:else if kind === 'phrase'}
    <label class="len"><span>Words <b>{o.phrase.words}</b></span><input type="range" min={PHRASE[0]} max={PHRASE[1]} bind:value={o.phrase.words} /></label>
    <div class="o"><label><input class="n" maxlength="3" bind:value={o.phrase.sep} />between words</label><label><input type="checkbox" bind:checked={o.phrase.caps} />Capitalize</label><label><input type="checkbox" bind:checked={o.phrase.num} />Add a number</label></div>
  {:else}
    <label class="f"><span>Kind</span><select bind:value={o.user.kind}><option value="word">Random word</option><option value="plus">Your email with a random tag</option><option value="catchall">Random address at your domain</option>{#if store.real}<option value="alias">Alias from an email service</option>{/if}</select></label>
    {#if isAlias}<AliasMaker {site} onmade={(v) => (alias = v)} />
    {:else if o.user.kind === 'word' || o.user.kind === 'alias'}<div class="o"><label><input type="checkbox" bind:checked={o.user.caps} />Capitalize</label><label><input type="checkbox" bind:checked={o.user.num} />Add a number</label></div>
    {:else if o.user.kind === 'plus'}<label class="f"><span>Your email</span><input type="email" bind:value={o.user.email} placeholder={mail} spellcheck="false" /></label><p class="mut">Mail to it still reaches you, if your provider supports plus addresses. Gmail and Outlook do.</p>
    {:else}<label class="f"><span>Your domain</span><input bind:value={o.user.domain} placeholder="example.com" spellcheck="false" /></label><p class="mut">Only works if your domain accepts mail for every address.</p>{/if}
  {/if}
  {#if onuse}<button type="button" class="btn go" disabled={!value} onclick={() => onuse(value)}>Use this {NAME[kind].toLowerCase()}</button>
  {:else}<button type="button" class="btn primary go" disabled={!value} onclick={() => store.copy(value, NAME[kind])}><Copy size={15} />Copy {NAME[kind].toLowerCase()}</button>{/if}
</div>
<style>
  .g { display: grid; gap: 12px; } .boxed { padding: 12px; background: var(--bar); border: 1px solid var(--line); border-radius: 8px; }
  .tabs { display: flex; gap: 4px; padding: 3px; border: 1px solid var(--field-line); border-radius: 8px; justify-self: start; position: relative; } .tabs label { padding: 5px 12px; border-radius: 5px; font-weight: 600; color: var(--mut); } .tabs label:hover { background: var(--row-hover); color: var(--fg); } .tabs .on, .tabs .on:hover { background: var(--act); color: var(--act-fg); } .tabs label:focus-within { outline: 2px solid var(--focus); outline-offset: 1px; }
  .v { display: flex; align-items: center; gap: 8px; min-height: 64px; justify-content: space-between; } .out { min-width: 0; max-height: 110px; overflow: auto; }
  .len { display: grid; grid-template-columns: 96px 1fr; align-items: center; } .len b { font-variant-numeric: tabular-nums; } .o { display: flex; flex-wrap: wrap; gap: 8px 16px; } .o label { display: flex; gap: 6px; align-items: center; } .n { width: 54px; padding: 4px 6px; } .go { justify-self: start; } p { max-width: 65ch; font-size: 13px; }
</style>
