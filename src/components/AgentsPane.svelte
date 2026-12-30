<script lang="ts">
  import { ago, store } from '../lib/store.svelte'
  import { live, type AgentEvent, type AgentKey } from '../lib/live'
  import AgentShares from './AgentShares.svelte'
  import Pane from './Pane.svelte'
  const g = $derived(store.agents)
  let busy = $state(false), error = $state('')
  $effect(() => { void store.loadAgents(); const t = setInterval(() => void store.loadAgents(), 2000); return () => clearInterval(t) })
  async function act(f: () => Promise<unknown>) { busy = true; error = ''; try { await f() } catch (e) { error = String(e) } finally { busy = false; await store.loadAgents() } }
  const item = (k: AgentKey) => store.itemById.get(`${k.acc}:${k.item}`)?.name ?? (store.acc(k.acc)?.locked ? `Item in ${store.acc(k.acc).name} (locked)` : 'Deleted item')
  const items = (l: AgentKey[]) => [...new Set(l.map(item))].join(', ')
  const verb = { request: 'Requests to', connect: 'MCP server', run: 'Program', login: 'Sign in to', import: 'Saved from', switch: 'Settings in', move: 'Moved from', clean: 'Removed from', fnox: 'Command', browser: 'Browser' }
  const first = (s: string) => s.split('\n')[0]
  const since = (at: number) => { const t = ago(at * 1000); return t === 'now' ? 'just now' : `${t} ago` }
  const outcome = (e: AgentEvent) => ({ allowed: 'You allowed it', rule: 'Already allowed', quiet: 'Without asking', declined: 'Not allowed' })[e.how]
  const add = $derived(g ? `claude mcp add --scope user vault -- "${g.program}" mcp` : '')
  const drop = 'claude mcp remove --scope user vault'
  const setup = $derived(g ? `& "${g.program}" fnox-setup` : '')
  const copy = (s: string) => { void navigator.clipboard.writeText(s); store.say('Command copied') }
</script>
<Pane title="Agent access">
  {#if g}
    <div class="top"><p>Agents such as Claude can use keys and logins you share, without ever seeing them. You decide how often you're asked.</p><button class="btn" class:primary={!g.on} disabled={busy} onclick={() => act(() => live.agentsSet(!g.on))}>{g.on ? 'Turn off' : 'Turn on'}</button></div>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if g.on}
      <section><h3>Shared with agents</h3>
        {#if !g.places.length}<p class="mut">Nothing yet. Right-click a folder, a collection or an item and choose <b>Let agents use this</b>. A folder just for keys works best.</p>{/if}
        {#if g.places.length}<AgentShares {g} />{/if}
        {#if g.places.length}<p class="mut">Select a folder to change everything in it, or single items to make exceptions. New items in a folder follow the folder. You're still asked when a key would be printed and when new keys are saved. Virtual machines have their own switch for <b>Don't ask</b>.</p>{/if}
        {#each Object.entries(g.unsaved) as [acc, why] (acc)}<p class="err">{store.acc(acc)?.name}: this list isn't saved in Bitwarden yet. {why}</p>{/each}
        {#if g.places.length}<p class="mut">Your other computers get this list through Bitwarden. How to ask goes along with it. Approvals and turning this on stay on each computer.</p>{/if}
      </section>
      <section><h3>Connect Claude Code</h3>
        {#if g.moved}<div class="note"><p><b>Something still uses the helper in the app's folder.</b> That works, but Scoop can't update the app while it runs. If it's Claude Code, remove the old connection first, then add it again with the command below. If it's a browser, restart the browser.</p>
          <div class="cmd"><code>{drop}</code><button class="btn" onclick={() => copy(drop)}>Copy</button></div></div>{/if}
        <p>Run this once in a terminal, then restart Claude Code.</p>
        <div class="cmd"><code>{add}</code><button class="btn" onclick={() => copy(add)}>Copy</button></div>
        <p class="mut">To set up another MCP server that needs a key, right-click its item and choose <b>Use as an MCP key</b>.</p>
      </section>
      <section><h3>Connect fnox</h3>
        <p>Run this once in PowerShell. Then right-click an item and choose <b>Copy fnox reference</b> to use it in a <code class="in">fnox.toml</code>.</p>
        <div class="cmd"><code>{setup}</code><button class="btn" onclick={() => copy(setup)}>Copy</button></div>
      </section>
      {#if g.live.length}<section><h3>In use now</h3>
        <ul>{#each g.live as l (l.id)}<li><span class="tx"><b class="cut">{items(l.keys)}</b><span class="mut cut" title={l.target}>{verb[l.kind]} {first(l.target)}, started by {l.who} {since(l.at)}</span></span><button class="btn" onclick={() => act(() => live.agentsStop(l.id))}>Stop</button></li>{/each}</ul>
        <p class="mut">These keep running when the vault locks.</p></section>{/if}
      {#if g.rules.length}<section><h3>Always allowed</h3>
        <ul>{#each g.rules as r (r.id)}<li><span class="tx"><b class="cut">{items(r.keys)}</b><span class="mut cut" title={r.target}>{verb[r.kind]} {first(r.target)}{r.vm ? `, for ${r.vm}` : ''}</span></span><button class="btn" disabled={busy} onclick={() => act(() => live.agentsDropRule(r.id))}>Ask again</button></li>{/each}</ul></section>{/if}
      {#if g.log.length}<section><h3>History</h3>
        <ul class="log">{#each g.log as e}<li><span class="tx"><span class="cut">{items(e.keys) || 'Nothing'}</span><span class="mut cut" title={e.target}>{verb[e.kind]} {first(e.target)}, by {e.who}</span></span><span class="when"><span class:err={e.how === 'declined'}>{outcome(e)}</span><span class="mut">{since(e.at)}</span></span></li>{/each}</ul></section>{/if}
    {/if}
  {/if}
</Pane>
<style>
  p { max-width: 65ch; } .top { display: flex; gap: 24px; align-items: flex-start; justify-content: space-between; } .top .btn { flex: none; }
  section { display: grid; gap: 8px; border-top: 1px solid var(--line); padding-top: 16px; } h3 { font-size: 15px; }
  ul { list-style: none; padding: 0; margin: 0; } li { display: flex; align-items: center; gap: 12px; min-height: 48px; } li + li { border-top: 1px solid var(--line); } .tx { display: grid; min-width: 0; flex: 1; } li .btn { flex: none; }
  .cmd { display: flex; gap: 10px; align-items: center; background: var(--bar); border: 1px solid var(--line); border-radius: 6px; padding: 8px 8px 8px 12px; } code { flex: 1; min-width: 0; overflow-wrap: anywhere; font: 13px/1.5 ui-monospace, 'Cascadia Mono', Consolas, monospace; }
  .in { flex: none; } .note { display: grid; gap: 8px; }
  .log { max-height: 260px; overflow: auto; } .when { display: grid; justify-items: end; flex: none; font-size: 13px; padding-right: 6px; }
</style>
