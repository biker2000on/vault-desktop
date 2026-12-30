<script lang="ts">
  import { store } from '../lib/store.svelte'
  import { live } from '../lib/live'
  import Pane from './Pane.svelte'
  const g = $derived(store.agents)
  let busy = $state(false), error = $state(''), name = $state('')
  $effect(() => { void store.loadAgents(); const t = setInterval(() => void store.loadAgents(), 1500); return () => clearInterval(t) })
  async function act(f: () => Promise<unknown>) { busy = true; error = ''; try { await f() } catch (e) { error = String(e) } finally { busy = false; await store.loadAgents() } }
  const pair = $derived(g?.pairing ? `vault-agent pair ${g.pairing.code}` : '')
  const INSTALL = ['scoop bucket add biker2000on https://github.com/biker2000on/scoop-bucket', 'scoop install biker2000on/vault-agent']
  const copy = (s: string) => { void navigator.clipboard.writeText(s); store.say('Command copied') }
  const same = (a: { acc: string; kind: string; place: string }, b: { acc: string; kind: string; place: string }) => a.acc === b.acc && a.kind === b.kind && a.place === b.place
</script>
<Pane title="Virtual machines">
  <p>Claude and fnox in a VMware virtual machine can use the vaults on this PC. Each machine gets only what you pick for it, and you decide here how often you're asked.</p>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if g && !g.on}<div class="set"><span>Agent access is turned off</span><button class="btn primary" disabled={busy} onclick={() => act(() => live.agentsSet(true))}>Turn on</button></div>
  {:else if g}
    {#each g.vms as v (v.id)}
      <section aria-label={v.name}><div class="top"><h3>{v.name}</h3><button class="btn" disabled={busy} aria-label="Remove {v.name}" onclick={() => act(() => live.vmForget(v.id))}>Remove</button></div>
        {#if g.places.length}<ul>{#each g.places as x (x.acc + x.kind + x.place)}{@const y = store.sideName(x)}<li><label><input type="checkbox" disabled={busy} checked={v.places.some((p) => same(p, x))} onchange={(e) => { const on = e.currentTarget.checked; void act(() => live.vmShare(v.id, x, on)) }} /><span class="tx"><b class="cut">{y.path || (y.locked ? 'Locked' : x.kind === 'item' ? 'Deleted item' : 'Folder not found')}</b><span class="mut cut">{y.vault}</span></span></label></li>{/each}</ul>
        {:else}<p class="mut">There is nothing to pick yet. Right-click a folder or an item, choose <b>Let agents use this</b>, then come back.</p>{/if}
        {#if g.places.length && !v.places.length}<p class="mut">{v.name} can't use anything until you pick something.</p>{/if}
        {#if v.places.length}<label class="quiet"><input type="checkbox" disabled={busy} checked={v.quiet} onchange={(e) => { const x = e.currentTarget, on = x.checked; x.checked = v.quiet; void act(() => live.vmQuiet(v.id, on)) }} /><span><b>Don't ask for {v.name} either</b><span class="mut">Keys set to <b>Don't ask</b> under Agent access then go to {v.name} without asking you. Anything running in there could take them, so only turn this on for a machine you trust.</span></span></label>{/if}
      </section>
    {/each}
    <section><h3>Add a virtual machine</h3>
      {#if g.pairing}
        <p>Do this inside <b>{g.pairing.name}</b>, in PowerShell:</p>
        <ol>
          <li>Install the helper with Scoop, if it isn't there yet:{#each INSTALL as c}<div class="cmd"><code>{c}</code><button class="btn" onclick={() => copy(c)}>Copy</button></div>{/each}</li>
          <li>Pair it with this PC:<div class="cmd"><code>{pair}</code><button class="btn" onclick={() => copy(pair)}>Copy</button></div></li>
        </ol>
        <div class="top"><p class="mut" role="status">Waiting for {g.pairing.name}. The code works once, for {Math.max(1, Math.ceil(g.pairing.left / 60))} more {g.pairing.left > 60 ? 'minutes' : 'minute'}.</p><button class="btn" disabled={busy} onclick={() => act(() => live.vmCancel())}>Cancel</button></div>
      {:else}
        <form onsubmit={(e) => { e.preventDefault(); void act(async () => { await live.vmPair(name); name = '' }) }}><label class="f"><span>Name</span><input type="text" bind:value={name} maxlength="40" autocomplete="off" spellcheck="false" /></label><button class="btn" class:primary={!!name.trim()} disabled={busy || !name.trim()}>Get a code</button></form>
        <p class="mut">Pair a machine after you copy or clone it. A copy of a paired machine can use the same keys.</p>
      {/if}
    </section>
    <p class="mut">A program you allow in a virtual machine gets the real key there. This PC can't check what the machine really runs.</p>
  {/if}
</Pane>
<style>
  p { max-width: 65ch; } section { display: grid; gap: 8px; border-top: 1px solid var(--line); padding-top: 16px; } h3 { font-size: 15px; } .top { display: flex; gap: 24px; align-items: center; justify-content: space-between; } .btn { flex: none; }
  ul { list-style: none; padding: 0; margin: 0; } li + li { border-top: 1px solid var(--line); } ul label { display: flex; align-items: center; gap: 12px; min-height: 46px; } ul input { width: 16px; height: 16px; accent-color: var(--act); flex: none; } .tx { display: grid; min-width: 0; }
  .quiet { display: flex; gap: 12px; padding: 10px 0 4px; border-top: 1px solid var(--line); } .quiet input { margin-top: 2px; } .quiet > span { display: grid; gap: 2px; max-width: 65ch; }
  ol { margin: 0; padding-left: 20px; display: grid; gap: 12px; } ol li + li { border: 0; } .cmd { display: flex; gap: 10px; align-items: center; background: var(--bar); border: 1px solid var(--line); border-radius: 6px; padding: 8px 8px 8px 12px; margin-top: 6px; } code { flex: 1; min-width: 0; overflow-wrap: anywhere; user-select: text; font: 13px/1.5 var(--mono); }
  form { display: flex; gap: 10px; align-items: flex-end; } form label { flex: 1; max-width: 320px; }
</style>
