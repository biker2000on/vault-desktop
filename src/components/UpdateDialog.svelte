<script lang="ts">
  import { Copy } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { live } from '../lib/live'
  import Modal from './Modal.svelte'
  const u = $derived(store.update), steps = ['scoop update', 'scoop update vault-desktop']
  const close = () => (store.dialog = null)
</script>
{#if u}<Modal title="Version {u.version} is out" onclose={close} width={500}>
  {#if u.scoop}
    <p>Quit Vault Desktop from its tray icon and close Claude Code, because Scoop can't replace files that are in use. Then run these in a terminal:</p>
    {#each steps as x}<div class="path"><code>{x}</code><button class="btn" aria-label="Copy {x}" onclick={() => store.copy(x, 'Command')}><Copy size={15} />Copy</button></div>{/each}
  {:else}<p>This copy wasn't installed with Scoop, so download the new one from its release page.</p>{/if}
  {#snippet footer()}<button class="btn" onclick={() => live.openWebsite(u.url).catch((e) => store.say(String(e)))}>What's new</button><button class="btn primary" onclick={close}>Close</button>{/snippet}
</Modal>{/if}
<style>p { max-width: 65ch; } .path { display: flex; gap: 6px; align-items: center; } code { flex: 1; min-width: 0; user-select: text; font: 13px/1.4 var(--mono); background: var(--bar); border: 1px solid var(--line); border-radius: 6px; padding: 7px 10px; }</style>
