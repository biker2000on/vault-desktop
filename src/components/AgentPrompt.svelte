<script lang="ts">
  import { store } from '../lib/store.svelte'
  import { live, type AgentPrompt } from '../lib/live'
  import AgentImport from './AgentImport.svelte'
  import Modal from './Modal.svelte'
  import Unlock from './Unlock.svelte'
  let { p }: { p: AgentPrompt } = $props()
  let how = $state<'once' | 'session' | 'always'>('once'), sent = $state(false), chosen = $state('')
  const shut = $derived(store.accounts.filter((a) => p.accounts.includes(a.id) && a.locked))
  const acc = $derived(shut.find((a) => a.id === chosen) ?? shut[0])
  const who = $derived(p.who.charAt(0).toUpperCase() + p.who.slice(1))
  const names = $derived([...new Set(p.keys.map((k) => store.itemById.get(`${k.acc}:${k.item}`)?.name ?? 'an item'))])
  const host = $derived.by(() => { try { return new URL(p.target).host } catch { return p.target } })
  const title = $derived(p.kind === 'login' ? `Let ${who} sign in to ${host}?` : `Let ${who} use ${names.join(' and ')}?`)
  const deny = () => void live.agentAnswer(p.id, null)
  function allow() { sent = true; void live.agentAnswer(p.id, how) }
</script>
{#if p.stage === 'unlock' && acc}
  <Modal title={p.kind === 'import' ? `${who} wants to save keys to a vault` : `${who} wants to use an item in ${acc.name}`} onclose={deny} width={440}>
    <p>{p.kind === 'import' ? 'Unlock the vault to choose which ones.' : 'Unlock the vault to see which one.'}</p>
    {#if p.kind === 'import' && shut.length > 1}<label class="f"><span>Vault to unlock</span><select value={acc.id} onchange={(e) => (chosen = e.currentTarget.value)}>{#each shut as a (a.id)}<option value={a.id}>{a.name}</option>{/each}</select></label>{/if}
    {#key acc.id}<Unlock account={acc} bare />{/key}
  </Modal>
{:else if p.stage === 'allow' && (p.kind === 'import' || p.kind === 'switch')}{#key p.id}<AgentImport {p} />{/key}
{:else if p.stage === 'allow'}
  <Modal {title} onclose={deny} width={520}>
    {#if p.kind === 'request'}<p>The key will be sent to <b>{host}</b>. {who} gets the answer, not the key.</p><pre>{p.detail}</pre>
    {:else if p.kind === 'connect'}<p>The key will be sent to the MCP server at <b>{host}</b> with every request {who} makes to it.</p><pre>{p.target}</pre>
    {:else if p.kind === 'login'}<p>The login opens in a separate browser window. {who} never gets the password, but can use the website as you once you're signed in.</p>
    {:else}<p>This program will get the key, and can do anything with it. Only allow a program you trust.</p><pre>{p.target}</pre>{/if}
    <dl>{#each p.keys as k}{@const i = store.itemById.get(`${k.acc}:${k.item}`)}<div><dt class="cut">{i?.name ?? 'Item'}</dt><dd class="mut cut">{[k.field === 'totp' ? 'one-time code' : k.field, k.name && `as ${k.name}`, store.acc(k.acc)?.name].filter(Boolean).join(', ')}</dd></div>{/each}</dl>
    {#if p.open}<p class="err">This address isn't encrypted. Others on the network could read the key.</p>{/if}
    <fieldset><legend>Allow this</legend>
      <label><input type="radio" value="once" bind:group={how} />Just this once</label>
      <label><input type="radio" value="session" bind:group={how} />Until the vault locks</label>
      <label><input type="radio" value="always" bind:group={how} />Always{p.kind === 'request' ? `, for anything on ${host}` : ''}</label>
    </fieldset>
    {#snippet footer()}<button class="btn" onclick={deny}>Deny</button><button class="btn primary" disabled={sent} onclick={allow}>{sent ? 'Confirm in Windows Hello…' : 'Allow'}</button>{/snippet}
  </Modal>
{/if}
<style>
  p { max-width: 65ch; } pre { margin: 0; padding: 10px 12px; background: var(--bar); border: 1px solid var(--line); border-radius: 6px; font: 13px/1.5 ui-monospace, 'Cascadia Mono', Consolas, monospace; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 170px; overflow: auto; }
  dl { margin: 0; border-block: 1px solid var(--line); } dl div { display: flex; justify-content: space-between; gap: 16px; padding: 8px 0; } dl div + div { border-top: 1px solid var(--line); } dt { font-weight: 600; min-width: 0; } dd { margin: 0; min-width: 0; }
  fieldset { border: 0; padding: 0; margin: 0; display: grid; gap: 2px; } legend { font-weight: 600; padding: 0 0 4px; } label { display: flex; align-items: center; gap: 10px; min-height: 30px; } input { width: 15px; height: 15px; accent-color: var(--act); }
</style>
