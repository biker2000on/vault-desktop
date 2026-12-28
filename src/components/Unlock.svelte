<script lang="ts">
  import { onDestroy } from 'svelte'
  import { Fingerprint } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { live, type Reply } from '../lib/live'
  import type { Account } from '../lib/types'
  /** `bare` leaves out the picture and heading, for use inside a dialog. */
  let { account, bare = false }: { account: Account; bare?: boolean } = $props()
  let busy = $state(false), stage = $state<'password' | 'method' | 'twostep' | 'device'>('password')
  let password = $state(''), code = $state(''), method = $state(0), error = $state('')
  const id = $derived(account.id), problem = $derived(store.real ? store.problemWith(account.id) : null)
  const focus = (el: HTMLElement) => el.focus()
  onDestroy(() => { password = code = ''; if (store.real && (stage === 'twostep' || stage === 'device')) void live.cancel(id) })

  const done = () => { if (store.resume !== null) store.palette = true }
  async function go(e: Event) {
    e.preventDefault()
    if (busy) return
    error = ''
    if (!store.real) { busy = true; await new Promise((r) => setTimeout(r, 500)); busy = false; store.unlock(account.id); return done() }
    let step: Promise<Reply>
    if (stage === 'password' || stage === 'method') {
      if (!password) { error = 'Enter your master password.'; return }
      step = live.unlock(id, password, stage === 'method' ? method : null)
    } else {
      if (!code.trim()) { error = 'Enter the code.'; return }
      step = live.answer(id, code)
    }
    busy = true
    try {
      const next = await store.advance(id, step)
      if (!next) { password = code = ''; return done() }
      stage = next.state === 'method' ? 'method' : next.kind
      if (stage !== 'method') password = ''
    } catch (x) {
      error = String(x); password = code = ''; stage = 'password'
    } finally { busy = false }
  }
  function back() { void live.cancel(id); stage = 'password'; password = code = error = '' }
  const hello = $derived(store.real && store.hello.includes(account.id) && account.engine === 'rbw')
  let asking = $state(false)
  async function withHello() {
    if (busy) return
    busy = asking = true; error = ''
    try { if (!(await store.advance(id, live.helloUnlock(id)))) return done() } catch (x) { error = String(x); store.hello = await live.helloState() } finally { busy = asking = false }
  }
  const label = $derived(!busy ? (stage === 'password' ? 'Unlock' : 'Continue') : stage === 'password' && store.real ? (account.engine === 'bw' ? 'Unlocking, this takes a few seconds…' : 'Unlocking…') : 'Unlocking…')
</script>
<section class:bare data-line={account.line}>
  <form onsubmit={go} aria-busy={busy}>
    {#if !bare}<svg width="120" height="28" aria-hidden="true"><path d="M14 14H106" stroke="var(--l)" stroke-width="5" /><circle cx="14" cy="14" r="9" fill="var(--bg)" stroke="var(--l)" stroke-width="5" /><circle cx="106" cy="14" r="9" fill="var(--here)" stroke="var(--l)" stroke-width="5" /></svg>
    <h1>Unlock {account.name}</h1><p class="mut">{account.email} on {account.server}</p>{:else}<p>Unlock {account.name} ({account.email}) to use it.</p>{/if}
    {#if !store.real}
      <label class="f"><span>Master password</span><input type="password" value="demo-only" readonly autocomplete="off" aria-describedby="demo-note" /></label>
      <p class="mut" id="demo-note">This is demo data, so the field is filled in and can't be typed in. Never enter your real master password here.</p>
    {:else if stage === 'password'}
      {#if hello}<button type="button" class="btn primary" disabled={busy || !!problem} onclick={withHello} {@attach focus}><Fingerprint size={17} />{asking ? 'Waiting for Windows Hello…' : 'Unlock with Windows Hello'}</button>{/if}
      <label class="f"><span>Master password</span><input type="password" bind:value={password} disabled={busy} autocomplete="off" aria-invalid={!!error} {@attach (el: HTMLElement) => { if (!hello) focus(el) }} /></label>
    {:else if stage === 'method'}
      <label class="f"><span>Two-step login with</span><select bind:value={method} disabled={busy} {@attach focus}><option value={0}>Authenticator app</option><option value={1}>Email</option><option value={3}>YubiKey</option></select></label>
      <p class="mut">Passkeys and Duo aren't supported here.</p>
    {:else}
      <label class="f"><span>{stage === 'device' ? 'Code from your email' : 'Two-step login code'}</span><input bind:value={code} disabled={busy} autocomplete="off" spellcheck="false" aria-invalid={!!error} {@attach focus} /></label>
      {#if stage === 'device'}<p class="mut">Bitwarden hasn't seen this app before, so it sent a code to {account.email}. You only need to do this once.</p>{/if}
    {/if}
    {#if error || problem}<p class="err" role="alert">{error || problem}</p>{/if}
    <button class="btn" class:primary={!hello || stage !== 'password'} disabled={busy || !!problem}>{asking ? 'Unlock' : label}</button>
    {#if store.real && account.engine === 'bw' && stage === 'password' && !busy}<p class="mut">This vault opens read-only through Bitwarden's own tool. rbw is faster and can move items and change folders. Switching asks you to sign in once more.</p><button type="button" class="btn" onclick={() => store.setEngine(id, 'rbw')}>Switch to rbw</button>{/if}
    {#if stage !== 'password' && !busy}<button type="button" class="btn" onclick={back}>Start again</button>{/if}
  </form>
</section>
<style>.bare { padding: 0; } .bare form { width: 100%; } section:not(.bare) { display: grid; place-items: center; background: var(--bg); padding: 24px; } form { width: min(380px, 100%); display: grid; gap: 14px; } h1 { font-size: 25px; } h1 + p { margin-top: -10px; } .btn { height: 38px; justify-content: center; }</style>
