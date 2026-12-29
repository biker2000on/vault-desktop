<script lang="ts">
  import { live, type TyperState } from '../lib/live'
  let now = $state<TyperState | null>(null), busy = $state(false), error = $state('')
  $effect(() => { live.typerState().then((s) => { now = s }, (e) => { error = String(e) }) })
  async function set(on: boolean) { busy = true; error = ''; try { now = await live.typerSet(on) } catch (e) { error = String(e) } finally { busy = false } }
</script>
<div class="set"><span>Type into VMware machines</span>
  {#if now === 'on'}<button class="btn" disabled={busy} onclick={() => set(false)}>{busy ? 'Turning off…' : 'Turn off'}</button>
  {:else}<button class="btn" disabled={busy || !now} onclick={() => set(true)}>{busy ? 'Waiting for Windows…' : now === 'old' ? 'Update' : 'Turn on'}</button>{/if}
</div>
{#if now === 'on'}<p class="mut">On. Choose what to type on a login, then click inside the machine.</p>
{:else if now === 'old'}<p class="mut">The typing helper is from an earlier version. Windows asks for administrator approval to update it.</p>
{:else}<p class="mut">Windows blocks ordinary programs from clicking and typing in a VMware machine. Turning this on puts a small typing helper in Program Files and trusts its signature on this PC. Windows asks for administrator approval once, as Windows PowerShell.</p>{/if}
{#if error}<p class="err" role="alert">{error}</p>{/if}
<style>p { max-width: 65ch; }</style>
