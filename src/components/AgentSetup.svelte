<script lang="ts">
  import { store } from '../lib/store.svelte'
  import type { Item } from '../lib/types'
  import Modal from './Modal.svelte'
  let { item }: { item: Item } = $props()
  let web = $state(true), url = $state(''), run = $state(''), name = $state(''), variable = $state('API_KEY'), header = $state(''), field = $state('')
  const plain = $derived([...(item.type === 'note' ? [] : item.data.password ? ['password'] : []), ...(item.notes ? ['notes'] : []), ...item.fields.filter((f) => f.name && f.value && (f.kind ?? 0) < 2).map((f) => f.name)])
  const picked = $derived(field || plain[0] || '')
  const quote = (s: string) => (/^[\w./:@=-]+$/.test(s) ? s : `"${s.replaceAll('"', '\\"')}"`)
  const label = $derived((name.trim() || item.name).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'server')
  const okay = $derived(web ? /^https?:\/\/[^\s"]+$/.test(url.trim()) : !!run.trim() && /^\w+$/.test(variable))
  const ref = $derived(quote(`${item.id}/${picked}`))
  const cmd = $derived(`claude mcp add --scope user ${label} -- "${store.agents?.program ?? ''}" ` + (web ? `connect ${quote(url.trim())} --item ${ref}${header.trim() ? ` --header ${quote(header.trim())}` : ''}` : `run --env ${variable}=${ref} -- ${run.trim()}`))
  const shared = $derived(store.sharedWithAgents(item))
  $effect(() => { void store.loadAgents() })
</script>
<Modal title="Use {item.name} as an MCP key" onclose={() => (store.dialog = null)} width={560}>
  <p>This makes a command that adds the MCP server to Claude Code. The key stays in your vault.</p>
  <fieldset><legend>Where the server is</legend><label><input type="radio" value={true} bind:group={web} />On the web</label><label><input type="radio" value={false} bind:group={web} />A program on this PC</label></fieldset>
  {#if web}<label class="f"><span>Address</span><input bind:value={url} placeholder="https://example.com/mcp" /></label>
    <label class="f"><span>Header the key goes in</span><input bind:value={header} placeholder="Authorization, as a bearer token" /></label>
  {:else}<label class="f"><span>Command that starts it</span><input bind:value={run} placeholder="npx -y some-mcp-server" /></label>
    <label class="f"><span>Variable it reads the key from</span><input bind:value={variable} /></label>{/if}
  <label class="f"><span>Name in Claude Code</span><input bind:value={name} placeholder={label} /></label>
  {#if plain.length > 1}<label class="f"><span>Which value is the key</span><select value={picked} onchange={(e) => (field = e.currentTarget.value)}>{#each plain as f}<option>{f}</option>{/each}</select></label>{/if}
  {#if !plain.length}<p class="err">This item has no password, notes or custom field to use.</p>
  {:else if !store.agents?.on}<p class="err">Agent access is off. Turn it on in Settings first.</p>
  {:else if !shared}<p class="err">This item isn't shared with agents. Right-click it and choose Let agents use this.</p>{/if}
  {#if okay && plain.length}<code>{cmd}</code>{/if}
  {#snippet footer()}<button class="btn" onclick={() => (store.dialog = null)}>Close</button><button class="btn primary" disabled={!okay || !plain.length} onclick={() => { void navigator.clipboard.writeText(cmd); store.say('Command copied. Run it in a terminal, then restart Claude Code.') }}>Copy command</button>{/snippet}
</Modal>
<style>
  p { max-width: 65ch; } fieldset { border: 0; padding: 0; margin: 0; display: flex; flex-wrap: wrap; gap: 4px 20px; } legend { font-weight: 600; padding: 0 0 4px; } fieldset label { display: flex; align-items: center; gap: 8px; } input[type=radio] { width: 15px; height: 15px; accent-color: var(--act); }
  code { background: var(--bar); border: 1px solid var(--line); border-radius: 6px; padding: 10px 12px; overflow-wrap: anywhere; font: 13px/1.5 ui-monospace, 'Cascadia Mono', Consolas, monospace; }
</style>
