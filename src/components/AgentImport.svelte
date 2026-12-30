<script lang="ts">
  import { store, s } from '../lib/store.svelte'
  import { live, type AgentPrompt } from '../lib/live'
  import { within } from '../lib/places'
  import Modal from './Modal.svelte'
  let { p }: { p: AgentPrompt } = $props()
  let off = $state<number[]>([]), chosen = $state(''), sent = $state(false)
  const who = $derived(p.who.charAt(0).toUpperCase() + p.who.slice(1))
  const env = $derived(p.detail === 'fnox')
  /** For each key the existing item to use, or -1 for a new one. */
  let from = $state<Record<number, number>>({})
  const source = (n: number) => from[n] ?? p.entries[n].pick ?? -1
  const on = $derived(p.entries.map((_, n) => n).filter((n) => !off.includes(n)))
  const take = $derived(on.filter((n) => source(n) < 0)), reuse = $derived(on.filter((n) => source(n) >= 0))
  const known = $derived(p.entries.filter((e) => e.pick !== null).length)
  const label = $derived(!reuse.length ? `Save ${s(take.length, 'key')}` : !take.length ? `Use ${s(reuse.length, 'key')} from your vault` : `Save ${take.length} new, use ${reuse.length} from your vault`)
  /** Every open, writable place that agents may use. */
  const homes = $derived.by(() => {
    const tops = (store.agents?.places ?? []).map((x) => store.placeById.get(`${x.acc}:${x.place}`)).filter((x) => !!x)
    return store.places.filter((x) => !x.readOnly && store.canWrite(store.accOf(x.kind, x.owner).id) && tops.some((t) => t.kind === x.kind && t.owner === x.owner && within(x.path, t.path)))
      .map((x) => ({ id: x.id, kind: x.kind, path: x.path, acc: store.accOf(x.kind, x.owner), org: x.kind === 'col' ? store.org(x.owner).name : '' })).sort((a, b) => a.acc.name.localeCompare(b.acc.name) || a.path.localeCompare(b.path))
  })
  const home = $derived(homes.find((h) => h.id === chosen) ?? homes.find((h) => h.path.toLowerCase() === p.detail.toLowerCase()) ?? homes[0])
  const deny = () => void live.agentAnswer(p.id, null)
  function save() { if (take.length && !home) return; sent = true; void live.agentAnswer(p.id, JSON.stringify({ take, reuse: reuse.map((n) => [n, source(n)]), to: take.length && home ? { acc: home.acc.id, kind: home.kind, place: home.id.slice(home.acc.id.length + 1) } : null })) }
  function change() { sent = true; void live.agentAnswer(p.id, 'once') }
</script>
{#if p.kind === 'import'}
  <Modal firm title={known === p.entries.length ? `Use ${s(known, 'key')} from your vault?` : `Save ${s(p.entries.length, 'key')} to your vault?`} onclose={deny} width={680}>
    <p>{who} found {p.entries.length === 1 ? 'this key' : 'these keys'} in a file. {who} sees the {p.entries.length === 1 ? 'name' : 'names'}, not what {p.entries.length === 1 ? 'it holds' : 'they hold'}. {`The file stays as it is.${!known || known === p.entries.length ? '' : known === 1 ? ' One of them is in your vault already.' : ` ${known} of them are in your vault already.`}`}</p>
    <pre>{p.target}</pre>
    <div class="list">{#each p.entries as e, n}<div class="key"><label><input type="checkbox" checked={!off.includes(n)} onchange={() => (off = off.includes(n) ? off.filter((x) => x !== n) : [...off, n])} /><span class="tx"><b class="cut">{e.title}</b><span class="mut cut">{e.name}{#if e.twin && source(n) < 0}, the same key as {e.twin}{/if}</span></span></label>
      {#if e.have.length && !off.includes(n)}<div class="had"><select aria-label="Where {e.name} comes from" value={source(n)} onchange={(x) => (from[n] = Number(x.currentTarget.value))}>{#each e.have as h, m}<option value={m}>Use {h.name || 'Untitled'} in {h.place}</option>{/each}<option value={-1}>Save a new copy</option></select>
        {#if source(n) >= 0 && !e.have[source(n)].shared}<span class="mut">Agents can then use everything in that item.</span>{:else if source(n) < 0 && e.pick === null}<span class="mut">Something in your vault has the same value. Choose it here only if it's the same key.</span>{/if}</div>{/if}
      {#if e.notes.length && !e.have.length}<p class="mut had">Also in the notes of {e.notes.slice(0, 3).join(', ')}{e.notes.length > 3 ? ' and others' : ''}, with other text. Agents can't take it from there.</p>{/if}</div>{/each}</div>
    {#if p.unchecked.length}<p class="mut">{p.unchecked.join(' and ')} {p.unchecked.length > 1 ? 'are' : 'is'} locked, so keys that are already there don't show up. To include {p.unchecked.length > 1 ? 'them' : 'it'}, choose Don't save, unlock {p.unchecked.length > 1 ? 'them' : 'it'} and try again.</p>{/if}
    {#if !take.length}{:else if home}<label class="f"><span>Folder to save in</span><select value={home.id} onchange={(e) => (chosen = e.currentTarget.value)}>{#each homes as h (h.id)}<option value={h.id}>{h.acc.name}: {h.org ? `${h.org}/` : ''}{h.path}</option>{/each}</select></label>
      {#if home.org}<p class="err">Everyone with access to this collection in {home.org} will be able to see {take.length === 1 ? 'this key' : 'these keys'}.</p>{/if}
    {:else}<p class="err">No folder that's shared with agents can be changed. Share one first, then try again.</p>{/if}
    {#snippet footer()}<button class="btn" onclick={deny}>Don't save</button><button class="btn primary" disabled={sent || !on.length || (take.length > 0 && !home)} onclick={save}>{sent ? 'Confirm in Windows Hello…' : label}</button>{/snippet}
  </Modal>
{:else}
  <Modal firm title={env ? `Let fnox take ${s(p.entries.length, 'key')} from your vault?` : `Take keys for ${s(p.entries.length, 'MCP server')} from your vault?`} onclose={deny} width={680}>
    <p>{env ? `${who} wants to list these keys in a fnox settings file. It says where each key is in your vault, not what it holds. Your .env file stays as it is.` : `${who} wants to change your MCP settings so the keys are no longer in the file. A copy of the file is kept.`}</p>
    <pre>{p.target}</pre>
    <div class="list">{#each p.entries as e}<div class="row"><span class="tx"><b class="cut">{e.name}</b>{#if e.title}<span class="mut cut">Only in {e.title}</span>{/if}</span></div>{/each}</div>
    <p class="mut">{env ? 'Vault Desktop asks before a command gets the keys.' : 'After you restart Claude Code, Vault Desktop asks once more before each server gets its key.'}</p>
    {#snippet footer()}<button class="btn" onclick={deny}>Don't change</button><button class="btn primary" disabled={sent} onclick={change}>{sent ? 'Confirm in Windows Hello…' : env ? 'Save settings' : 'Change settings'}</button>{/snippet}
  </Modal>
{/if}
<style>
  p { max-width: 65ch; } pre { margin: 0; padding: 10px 12px; background: var(--bar); border: 1px solid var(--line); border-radius: 6px; font: 13px/1.5 ui-monospace, 'Cascadia Mono', Consolas, monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
  .list { max-height: 380px; overflow: auto; border-block: 1px solid var(--line); } .list label, .row { display: flex; align-items: center; gap: 12px; min-height: 46px; padding: 4px 0; } .list > * + * { border-top: 1px solid var(--line); } .key { padding: 2px 0; } .had { margin: 0 0 8px 28px; display: grid; gap: 4px; } .had select { width: 100%; min-width: 0; } .tx { display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; flex: 1; } input[type=checkbox] { width: 16px; height: 16px; accent-color: var(--act); flex: none; }
</style>
