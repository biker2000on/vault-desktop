<script lang="ts">
  import { Copy } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { live, type BrowserState } from '../lib/live'
  import Pane from './Pane.svelte'
  let fox = $state(false)
  let now = $state<BrowserState | null>(null), busy = $state(false), error = $state('')
  const look = async () => { try { now = await live.browserState() } catch (e) { error = String(e) } }
  $effect(() => { void look(); const t = setInterval(look, 2000); return () => clearInterval(t) })
  async function run(f: () => Promise<void>) { busy = true; error = ''; try { await f(); await look() } catch (e) { error = String(e) } busy = false }
</script>
<Pane title="Browser filling">
  <p>Fills usernames, passwords and one-time codes in Chrome, Edge, Brave or Firefox, and saves new ones. On a sign-in page, <b>Ctrl+Shift+L</b> fills the login you used last, and pressing it again fills the next one. <b>Alt+Shift+V</b> or a click on the extension shows the list. The number on the extension is how many logins fit the website.</p>
  {#if now?.on}
    <label class="f"><span>Browser</span><select bind:value={fox}><option value={false}>Chrome, Edge or Brave</option><option value={true}>Firefox</option></select></label>
    {#if fox}<ol>
      <li>In Firefox, open <b>about:debugging#/runtime/this-firefox</b>.</li>
      <li>Choose <b>Load Temporary Add-on</b> and pick <b>manifest.json</b> in this folder:<div class="path"><code>{now.firefoxFolder}</code><button class="btn" onclick={() => store.copy(now!.firefoxFolder, 'Folder path')}><Copy size={15} />Copy</button><button class="btn" onclick={() => live.browserFolder(true)}>Show</button></div></li>
      <li>Click the Vault Desktop extension, choose <b>Connect</b>, and confirm it here.</li>
    </ol>
    <p class="mut">Firefox removes it when you close Firefox, because it only keeps add-ons that Mozilla has signed. Then these steps have to be repeated.</p>
    {:else}<ol>
      <li>In your browser, open <b>chrome://extensions</b> and turn on <b>Developer mode</b>.</li>
      <li>Choose <b>Load unpacked</b> and pick this folder:<div class="path"><code>{now.folder}</code><button class="btn" onclick={() => store.copy(now!.folder, 'Folder path')}><Copy size={15} />Copy</button><button class="btn" onclick={() => live.browserFolder(false)}>Show</button></div></li>
      <li>Click the Vault Desktop extension, choose <b>Connect</b>, and confirm it here.</li>
      <li>Open <b>chrome://extensions/shortcuts</b> and set Vault Desktop's fill shortcut to <b>Ctrl+Shift+L</b>. Chrome doesn't do that by itself. If Bitwarden's extension has those keys, clear them there first.</li>
    </ol>{/if}
    <p>To be offered new logins as you sign in, open the extension and turn on <b>Offer to save</b>.</p>
    {#if now.browsers.length}<div><h3>Connected</h3><ul>{#each now.browsers as b (b.id)}<li><span>{b.name}<span class="mut">, since {new Date(b.at * 1000).toLocaleDateString()}</span></span><button class="btn" disabled={busy} aria-label="Disconnect {b.name}" onclick={() => run(() => live.browserForget(b.id))}>Disconnect</button></li>{/each}</ul></div>{:else}<p class="mut">No browser is connected yet.</p>{/if}
    <p class="mut">A login is offered only on the website it's saved for, and filled only when you press the shortcut or pick it. Once it's filled, that page and your other extensions can read it.</p>
  {:else if now}<p class="mut">You add a small extension to your browser yourself. It works only while Vault Desktop is running and your vault is unlocked.</p>{/if}
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#snippet footer()}{#if now?.on}<button class="btn" disabled={busy} onclick={() => run(() => live.browserSet(false))}>Turn off</button>{:else}<button class="btn primary" disabled={busy || !now} onclick={() => run(() => live.browserSet(true))}>Turn on</button>{/if}{/snippet}
</Pane>
<style>
  p { max-width: 65ch; } ol { padding-left: 20px; display: grid; gap: 10px; } .path { display: flex; gap: 6px; align-items: center; margin-top: 6px; } code { flex: 1; min-width: 0; overflow-wrap: anywhere; user-select: text; font: 13px/1.4 var(--mono); background: var(--bar); border: 1px solid var(--line); border-radius: 6px; padding: 7px 10px; }
  h3 { font-size: 15px; padding-bottom: 4px; } ul { list-style: none; padding: 0; } ul li { display: flex; justify-content: space-between; align-items: center; min-height: 42px; border-top: 1px solid var(--line); }
</style>
