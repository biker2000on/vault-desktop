<script lang="ts">
  import { store } from '../lib/store.svelte'
  import { live, type AgentPrompt } from '../lib/live'
  import AgentImport from './AgentImport.svelte'
  import AgentMove from './AgentMove.svelte'
  import Modal from './Modal.svelte'
  import Unlock from './Unlock.svelte'
  let { p }: { p: AgentPrompt } = $props()
  let sent = $state(''), chosen = $state(''), ready = $state(false)
  // a click meant for the window that was here a moment ago must not count
  $effect(() => { if (p.stage !== 'allow') return; const t = setTimeout(() => (ready = true), p.hello ? 0 : 700); return () => { clearTimeout(t); ready = false } })
  const shut = $derived(store.accounts.filter((a) => p.accounts.includes(a.id) && a.locked))
  const acc = $derived(shut.find((a) => a.id === chosen) ?? shut[0])
  const who = $derived(p.who === 'fnox' ? p.who : p.who.charAt(0).toUpperCase() + p.who.slice(1))
  const names = $derived([...new Set(p.keys.map((k) => store.itemById.get(`${k.acc}:${k.item}`)?.name ?? 'an item'))])
  const host = $derived.by(() => { try { return new URL(p.target).host } catch { return p.target } })
  const title = $derived(p.kind === 'login' ? `Let ${who} sign in to ${host}?` : `Let ${who} use ${names.join(' and ')}?`)
  const deny = () => void live.agentAnswer(p.id, null)
  function allow(how: 'once' | 'session' | 'always') { sent = how; void live.agentAnswer(p.id, how) }
  const lasting = $derived(!p.once && (!p.vm || p.kind === 'request' || p.kind === 'connect'))
</script>
{#if p.stage === 'unlock' && acc}
  <Modal firm title={p.kind === 'clean' ? `${who} wants to remove keys from files` : p.kind === 'import' || p.kind === 'move' ? `${who} wants to save keys to a vault` : p.kind === 'fnox' ? `${who} wants to use a key from a vault` : `${who} wants to use an item in ${acc.name}`} onclose={deny} width={440}>
    <p>{p.kind === 'clean' ? 'Unlock the vault that holds them, so they can be checked first.' : p.kind === 'import' || p.kind === 'move' ? 'Unlock the vault to choose which ones.' : p.kind === 'fnox' ? 'Unlock the vault that holds it.' : 'Unlock the vault to see which one.'}</p>
    {#if ['import', 'move', 'clean', 'fnox'].includes(p.kind) && shut.length > 1}<label class="f"><span>Vault to unlock</span><select value={acc.id} onchange={(e) => (chosen = e.currentTarget.value)}>{#each shut as a (a.id)}<option value={a.id}>{a.name}</option>{/each}</select></label>{/if}
    {#key acc.id}<Unlock account={acc} bare />{/key}
  </Modal>
{:else if p.stage === 'allow' && (p.kind === 'import' || p.kind === 'switch')}{#key p.id}<AgentImport {p} />{/key}
{:else if p.stage === 'allow' && (p.kind === 'move' || p.kind === 'clean')}{#key p.id}<AgentMove {p} />{/key}
{:else if p.stage === 'allow' && p.kind === 'browser'}
  <Modal firm title="Connect {who} to your vaults?" onclose={deny} width={460}>
    <p>The Vault Desktop extension in {who} will be able to fill logins on the websites they are saved for, while your vaults are unlocked. It fills one only when you click it.</p>
    <p class="err">Only allow this if you just clicked Connect in {who}.</p>
    {#snippet footer()}<button class="btn" onclick={deny}>Deny</button><button class="btn primary" disabled={!!sent} onclick={() => allow('once')}>{sent ? 'Confirm in Windows Hello…' : 'Connect'}</button>{/snippet}
  </Modal>
{:else if p.stage === 'allow'}
  <Modal firm {title} onclose={deny} width={760} calm={!p.hello}>
    {#if p.vm && p.kind !== 'request' && p.kind !== 'connect'}<p>{p.once ? `This hands ${p.keys.length === 1 ? 'the key' : 'the keys'} straight to whoever ran it in ${p.vm}. Only allow it if you just typed this yourself.` : `This program in the virtual machine ${p.vm} will get ${p.keys.length === 1 ? 'the key' : 'the keys'}.`}</p><p class="err">This PC can't check what {p.vm} really runs. Only allow this if you expect it.</p><pre>{p.target}</pre>
    {:else if p.kind === 'request'}<p>The key will be sent to <b>{host}</b>. {who} gets the answer, not the key.</p><pre>{p.detail}</pre>
    {:else if p.kind === 'connect'}<p>The key will be sent to the MCP server at <b>{host}</b> with every request {who} makes to it.</p><pre>{p.target}</pre>
    {:else if p.kind === 'login'}<p>The login opens in a separate browser window. {who} never gets the password, but can use the website as you once you're signed in.</p>
    {:else if p.kind === 'fnox' && p.once}<p class="err">This hands {p.keys.length === 1 ? 'the key' : 'the keys'} straight to whoever ran it. Only allow it if you just typed this yourself.</p><pre>{p.target}</pre>
    {:else if p.kind === 'fnox' && !p.detail}<p>fnox will start this program for {who}. The program gets {p.keys.length === 1 ? 'the key' : 'the keys'} and can do anything with {p.keys.length === 1 ? 'it' : 'them'}. {who} sees the output with {p.keys.length === 1 ? 'the key' : 'the keys'} hidden.</p><pre>{p.target}</pre>
    {:else}<p>This program will get the key, and can do anything with it. Only allow a program you trust.</p><pre>{p.target}</pre>{/if}
    <dl>{#each p.keys as k}{@const i = store.itemById.get(`${k.acc}:${k.item}`)}<div><dt>{i?.name ?? 'Item'}</dt><dd class="mut">{[k.field === 'totp' ? 'one-time code' : k.field, k.name && `as ${k.name}`, store.acc(k.acc)?.name].filter(Boolean).join(', ')}</dd></div>{/each}</dl>
    {#if p.open}<p class="err">This address isn't encrypted. Others on the network could read the key.</p>{/if}
    {#if lasting}<p class="mut"><b>Always</b> covers {p.kind === 'request' ? `anything on ${host}` : p.kind === 'connect' ? 'this server' : p.kind === 'login' ? 'signing in there' : 'exactly this command, in this folder'}. To be asked less, change it under Settings, Agent access.</p>{/if}
    {#snippet footer()}
      <button class="btn deny" onclick={deny}>Deny</button>
      {#if sent && p.hello}<span class="wait" role="status">Confirm in Windows Hello…</span>{/if}
      {#if lasting}<button class="btn" disabled={!!sent || (!p.hello && !ready)} onclick={() => allow('always')}>Always</button>{/if}
      {#if !p.once}<button class="btn" disabled={!!sent || (!p.hello && !ready)} onclick={() => allow('session')}>Until the vault locks</button>{/if}
      <button class="btn primary" disabled={!!sent || (!p.hello && !ready)} onclick={() => allow('once')}>Allow once</button>
    {/snippet}
  </Modal>
{/if}
<style>
  p { max-width: 65ch; } pre { margin: 0; padding: 10px 12px; background: var(--bar); border: 1px solid var(--line); border-radius: 6px; font: 13px/1.5 ui-monospace, 'Cascadia Mono', Consolas, monospace; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 300px; overflow: auto; }
  dl { margin: 0; border-block: 1px solid var(--line); } dl div { display: flex; justify-content: space-between; gap: 16px; padding: 8px 0; } dl div + div { border-top: 1px solid var(--line); } dt { font-weight: 600; } dd { margin: 0; text-align: right; } dt, dd { min-width: 0; overflow-wrap: anywhere; }
  .deny { margin-right: auto; } .wait { align-self: center; color: var(--mut); }
</style>
