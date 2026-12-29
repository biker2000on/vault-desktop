<script lang="ts">
  import { live, type PasskeyState } from '../lib/live'
  let now = $state<PasskeyState | null>(null), busy = $state(false), error = $state('')
  const look = async () => { if (busy) return; try { now = await live.passkeysState() } catch (e) { error = String(e) } }
  $effect(() => { void look(); const t = setInterval(() => { if (now === 'waiting') void look() }, 2000); return () => clearInterval(t) })
  async function set(on: boolean) { busy = true; error = ''; try { now = await live.passkeysSet(on) } catch (e) { error = String(e) } finally { busy = false } }
</script>
<div class="set"><span>Answer Windows passkey prompts</span>
  {#if now === 'on' || now === 'waiting' || now === 'moved'}<button class="btn" disabled={busy} onclick={() => set(false)}>{busy ? 'Turning off…' : 'Turn off'}</button>
  {:else if now !== 'unsupported'}<button class="btn" disabled={busy || (!now && !error)} onclick={() => set(true)}>{busy ? 'Turning on…' : 'Turn on'}</button>{/if}
</div>
{#if now === 'waiting'}<div class="note"><p><b>One switch left.</b> In Windows Settings, turn on Vault Desktop under Passkeys, Advanced options.</p><button class="btn primary" onclick={() => live.passkeysSettings()}>Open Windows Settings</button></div>
{:else if now === 'moved'}<div class="note"><p><b>Passkeys don't work right now.</b> Windows still sends requests to another copy of Vault Desktop. After this, turn Vault Desktop on in Windows Settings again.</p><button class="btn primary" disabled={busy} onclick={() => set(true)}>Use this copy</button></div>
{:else if now === 'on'}<p class="mut">On. Vault Desktop is offered when an app or website asks for a passkey.</p>
{:else if now === 'unsupported'}<p class="mut">This version of Windows can't use other apps for passkeys. It needs Windows 11 24H2 or later, fully updated.</p>{/if}
{#if now && now !== 'unsupported'}<p class="mut">While this is on, Windows keeps a list of your passkeys' websites, usernames, entry names and vault names, even when your vaults are locked. The keys stay in your vault.</p>{/if}
{#if error}<p class="err" role="alert">{error}</p>{/if}
<style>.note { background: var(--bar); border-radius: 6px; padding: 12px 13px; display: grid; gap: 10px; justify-items: start; } p { max-width: 65ch; }</style>
