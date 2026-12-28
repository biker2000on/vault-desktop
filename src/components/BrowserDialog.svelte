<script lang="ts">
  import { Copy } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { live, type BrowserState } from '../lib/live'
  import Modal from './Modal.svelte'
  let now = $state<BrowserState | null>(null), busy = $state(false), error = $state('')
  const look = async () => { try { now = await live.browserState() } catch (e) { error = String(e) } }
  $effect(() => { void look(); const t = setInterval(look, 2000); return () => clearInterval(t) })
  async function run(f: () => Promise<void>) { busy = true; error = ''; try { await f(); await look() } catch (e) { error = String(e) } busy = false }
</script>
<Modal title="Browser filling" onclose={() => (store.dialog = null)} width={560}>
  <p>Fills usernames, passwords and one-time codes in Chrome, Edge or Brave. Press Alt+Shift+V on a sign-in page, or click the extension.</p>
  {#if now?.on}
    <ol>
      <li>In your browser, open <b>chrome://extensions</b> and turn on <b>Developer mode</b>.</li>
      <li>Choose <b>Load unpacked</b> and pick this folder:<div class="path"><code>{now.folder}</code><button class="btn" onclick={() => store.copy(now!.folder, 'Folder path')}><Copy size={15} />Copy</button><button class="btn" onclick={() => live.browserFolder()}>Show</button></div></li>
      <li>Click the Vault Desktop extension, choose <b>Connect</b>, and confirm it here.</li>
    </ol>
    {#if now.browsers.length}<div><h3>Connected</h3><ul>{#each now.browsers as b (b.id)}<li><span>{b.name}<span class="mut">, since {new Date(b.at * 1000).toLocaleDateString()}</span></span><button class="btn" disabled={busy} aria-label="Disconnect {b.name}" onclick={() => run(() => live.browserForget(b.id))}>Disconnect</button></li>{/each}</ul></div>{:else}<p class="mut">No browser is connected yet.</p>{/if}
    <p class="mut">A login is offered only on the website it's saved for, and filled only when you click it. Once it's filled, that page and your other extensions can read it.</p>
  {:else if now}<p class="mut">You add a small extension to your browser yourself. It works only while Vault Desktop is running and your vault is unlocked.</p>{/if}
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#snippet footer()}{#if now?.on}<button class="btn" disabled={busy} onclick={() => run(() => live.browserSet(false))}>Turn off</button><button class="btn primary" onclick={() => (store.dialog = null)}>Done</button>{:else}<button class="btn" onclick={() => (store.dialog = null)}>Cancel</button><button class="btn primary" disabled={busy || !now} onclick={() => run(() => live.browserSet(true))}>Turn on</button>{/if}{/snippet}
</Modal>
<style>
  p { max-width: 65ch; } ol { padding-left: 20px; display: grid; gap: 10px; } .path { display: flex; gap: 6px; align-items: center; margin-top: 6px; } code { flex: 1; min-width: 0; overflow-wrap: anywhere; user-select: text; font: 13px/1.4 var(--mono); background: var(--bar); border: 1px solid var(--line); border-radius: 6px; padding: 7px 10px; }
  h3 { font-size: 15px; padding-bottom: 4px; } ul { list-style: none; padding: 0; } ul li { display: flex; justify-content: space-between; align-items: center; min-height: 42px; border-top: 1px solid var(--line); }
</style>
