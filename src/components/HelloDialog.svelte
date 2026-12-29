<script lang="ts">
  import { untrack } from 'svelte'
  import { store } from '../lib/store.svelte'
  import Modal from './Modal.svelte'
  let { acc }: { acc: string } = $props()
  let password = $state(''), busy = $state(false), error = $state('')
  const back = () => (store.dialog = { kind: 'settings', at: 'security' })
  // the dialog is for one vault, and still names it while it closes
  const id = untrack(() => acc), name = store.acc(id).name
  async function go(e: Event) {
    e.preventDefault()
    if (busy) return
    if (!password) { error = 'Enter your master password.'; return }
    busy = true; error = ''
    error = (await store.setHello(id, password)) ?? ''
    password = ''; busy = false
    if (!error) { back(); store.say(`${name} now opens with Windows Hello`) }
  }
</script>
<Modal title="Unlock {name} with Windows Hello" onclose={back} width={460}>
  <form id="hello" onsubmit={go}>
    <p>Your face, fingerprint or PIN will open this vault on this PC.</p>
    <p class="mut">The vault's key is kept on this PC, locked by Windows Hello. Your master password isn't kept. Anyone who knows your Windows PIN can then open this vault.</p>
    <label class="f"><span>Master password for {name}</span><input type="password" bind:value={password} disabled={busy} autocomplete="off" aria-invalid={!!error} {@attach (el: HTMLElement) => el.focus()} /></label>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </form>
  {#snippet footer()}<button class="btn" onclick={back}>Cancel</button><button class="btn primary" form="hello" disabled={busy}>{busy ? 'Waiting for Windows Hello…' : 'Turn on'}</button>{/snippet}
</Modal>
<style>form { display: grid; gap: 14px; } p { max-width: 65ch; }</style>
