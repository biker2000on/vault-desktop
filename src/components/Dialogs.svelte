<script lang="ts">
  import { ArrowRight } from '@lucide/svelte'
  import { store, s } from '../lib/store.svelte'
  import type { Engine } from '../lib/types'
  import { join, leaf, parent, within } from '../lib/places'
  import Modal from './Modal.svelte'
  import Settings from './Settings.svelte'
  import Shortcuts from './Shortcuts.svelte'
  import MoveDialog from './MoveDialog.svelte'
  import PairDialog from './PairDialog.svelte'
  import AgentSetup from './AgentSetup.svelte'
  import Generator from './Generator.svelte'
  import SendsDialog from './SendsDialog.svelte'
  import HealthDialog from './HealthDialog.svelte'
  import DupesDialog from './DupesDialog.svelte'
  import HelloDialog from './HelloDialog.svelte'
  import UpdateDialog from './UpdateDialog.svelte'
  const d = $derived(store.dialog)
  const close = () => { store.dialog = null }
  let name = $state(''), email = $state(''), server = $state('bitwarden.com'), own = $state(''), engine = $state<Engine>('rbw'), tried = $state(false), failed = $state('')
  let into = $state<string | null>(null)
  $effect(() => { if (d?.kind !== 'movePlace') { into = null } })
  const mailOk = $derived(/^\S+@\S+\.\S+$/.test(email))
  async function add(e: Event) { e.preventDefault(); tried = true; if (!mailOk) return; const n = name.trim() || email.split('@')[1]; failed = (await store.addAccount(n, email.trim(), server === 'own' ? own : server, engine)) ?? ''; if (failed) return; close(); name = email = ''; tried = false }
</script>
{#if d?.kind === 'restructure'}
  <Modal title={d.title} onclose={close} width={620}>
    <p>Bitwarden stores each {d.place === 'col' ? 'collection' : 'folder'} as a full path, so {d.plan.changes.length} names will change. The items inside stay where they are.</p>
    <ul class="ch">{#each d.plan.changes as c}<li><span>{c.from}</span><ArrowRight size={15} /><b>{c.to}</b></li>{/each}</ul>
    {#snippet footer()}<button class="btn" onclick={close}>Cancel</button><button class="btn primary" onclick={() => { const f = d.apply; close(); f() }}>Change {d.plan.changes.length} names</button>{/snippet}
  </Modal>
{:else if d?.kind === 'deletePlace'}
  {@const gone = store.siblings(d.place, d.owner).filter((p) => within(p.path, d.path))}
  {@const inner = gone.filter((p) => p.path !== d.path).length}
  {@const n = store.counts.get(`${d.place}:${d.owner}:${d.path}`) ?? 0}
  {@const left = store.stranded(d.place, d.owner, d.path)}
  {@const lost = left.filter((i) => i.deleted).length}
  {#if left.length}
  <Modal title="{leaf(d.path)} can't be deleted yet" onclose={close}>
    <p>{s(left.length, 'item')} would be left in no collection, where only an owner of {store.org(d.owner).name} could find {left.length === 1 ? 'it' : 'them'}. Move {left.length === 1 ? 'it' : 'them'} to another collection first.{#if lost} {lost === left.length ? (lost === 1 ? 'It is' : 'They are') : `${lost} of them ${lost === 1 ? 'is' : 'are'}`} in the trash, so restore or delete {lost === 1 ? 'it' : 'them'} there.{/if}</p>
    {#snippet footer()}<button class="btn primary" onclick={() => { const x = d; close(); store.go({ kind: 'place', place: x.place, owner: x.owner, path: x.path }) }}>Show the items</button>{/snippet}
  </Modal>
  {:else}
  <Modal title="Delete {leaf(d.path)}?" onclose={close}>
    <p>{inner ? `${leaf(d.path)} and the ${s(inner, d.place === 'col' ? 'collection' : 'folder')} inside it will be deleted.` : `Only the ${d.place === 'col' ? 'collection' : 'folder'} is deleted.`}
      {#if n}{s(n, 'item')} will be kept and moved to {parent(d.path) || (d.place === 'col' ? store.org(d.owner).name : 'No folder')}.{:else}It has no items.{/if}{#if d.place === 'col'} This can't be undone.{/if}</p>
    {#snippet footer()}<button class="btn" onclick={close}>Cancel</button><button class="btn danger" onclick={() => { const x = d; close(); store.deletePlace(x.place, x.owner, x.path) }}>Delete {d.place === 'col' ? 'collection' : 'folder'}</button>{/snippet}
  </Modal>
  {/if}
{:else if d?.kind === 'movePlace'}
  {@const opts = ['', ...store.paths(d.place, d.owner).map((p) => p.path)].filter((p) => p !== parent(d.path) && !(p && within(p, d.path)))}
  <Modal title="Move {leaf(d.path)}" onclose={close} width={460}>
    <label class="f"><span>Move into</span><select bind:value={into}>{#each opts as p}<option value={p}>{p || 'Top level'}</option>{/each}</select></label>
    {#snippet footer()}<button class="btn" onclick={close}>Cancel</button><button class="btn primary" disabled={into === null} onclick={() => { const x = d, to = join(into!, leaf(d.path)); store.dialog = null; const e = store.movePlace(x.place, x.owner, x.path, to); if (e) store.say(e) }}>Move</button>{/snippet}
  </Modal>
{:else if d?.kind === 'move'}<MoveDialog ids={d.ids} start={d.dest} />
{:else if d?.kind === 'pair'}<PairDialog from={d.from} />
{:else if d?.kind === 'sends'}<SendsDialog />
{:else if d?.kind === 'health'}<HealthDialog />
{:else if d?.kind === 'dupes'}<DupesDialog acc={d.acc} items={d.items} />
{:else if d?.kind === 'hello'}<HelloDialog acc={d.acc} />
{:else if d?.kind === 'update'}<UpdateDialog />
{:else if d?.kind === 'agentSetup'}<AgentSetup item={d.item} />
{:else if d?.kind === 'generator'}<Modal title="Generator" onclose={close} width={480}><Generator /></Modal>
{:else if d?.kind === 'purge'}
  <Modal title="Delete {d.ids.length === 1 ? store.itemById.get(d.ids[0])?.name : s(d.ids.length, 'item')} forever?" onclose={close}>
    <p>This removes {d.ids.length === 1 ? 'it' : 'them'} from the vault on every device{d.ids.some((id) => store.itemById.get(id)?.org) ? ', for everyone who shares it' : ''}.{store.real ? ' It can\'t be undone.' : ''}</p>
    {#snippet footer()}<button class="btn" onclick={close}>Cancel</button><button class="btn danger" onclick={() => { const x = d.ids; close(); store.purge(x) }}>Delete forever</button>{/snippet}
  </Modal>
{:else if d?.kind === 'discard'}
  <Modal title="Discard your changes?" onclose={close} width={420}>
    <p>{store.draft?.item.name || 'This item'} has changes that aren't saved.</p>
    {#snippet footer()}<button class="btn" onclick={close}>Keep editing</button><button class="btn danger" onclick={() => { const f = d.next; close(); f() }}>Discard</button>{/snippet}
  </Modal>
{:else if d?.kind === 'addAccount'}
  <Modal title="Add account" onclose={close} width={440}>
    <form id="add" onsubmit={add} novalidate>
      <p class="mut">Every account stays signed in next to the others and locks on its own. {store.real ? 'You type your master password on the next screen.' : 'In the demo the new vault is empty and nothing is sent anywhere.'}</p>
      <label class="f"><span>Email</span><input type="email" bind:value={email} aria-invalid={tried && !mailOk} />{#if tried && !mailOk}<small class="err" role="alert">Enter a full email address, like sam@example.com.</small>{/if}</label>
      <label class="f"><span>Name in the sidebar</span><input bind:value={name} placeholder="Optional" /></label>
      <label class="f"><span>Server</span><select bind:value={server}><option value="bitwarden.com">bitwarden.com (US)</option><option value="bitwarden.eu">bitwarden.eu (EU)</option><option value="own">My own server</option></select></label>
      {#if server === 'own'}<label class="f"><span>Server address</span><input type="url" bind:value={own} placeholder="https://vault.example.com" spellcheck="false" /></label>{/if}
      {#if store.real}<label class="f"><span>Open it with</span><select bind:value={engine}><option value="rbw">rbw: fast, can make changes</option><option value="bw">bw: Bitwarden's own tool, read-only</option></select></label>{/if}
      {#if failed}<p class="err" role="alert">{failed}</p>{/if}
    </form>
    {#snippet footer()}<button class="btn" onclick={close}>Cancel</button><button class="btn primary" form="add">Add account</button>{/snippet}
  </Modal>
{:else if d?.kind === 'settings'}<Settings at={d.at} />
{:else if d?.kind === 'shortcuts'}
  <Modal title="Keyboard shortcuts" onclose={close} width={760}>
    <Shortcuts />
  </Modal>
{/if}
<style>
  p { max-width: 65ch; } form { display: grid; gap: 14px; } .ch { list-style: none; padding: 0; border: 1px solid var(--line); border-radius: 6px; max-height: 280px; overflow: auto; } .ch li { display: grid; grid-template-columns: minmax(0, 1fr) 16px minmax(0, 1fr); gap: 10px; align-items: center; padding: 8px 12px; overflow-wrap: anywhere; } .ch li + li { border-top: 1px solid var(--line); } .ch span { color: var(--mut); }
</style>
