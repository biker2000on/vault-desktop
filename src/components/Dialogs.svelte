<script lang="ts">
  import { ArrowRight } from '@lucide/svelte'
  import { store, s } from '../lib/store.svelte'
  import type { Engine } from '../lib/types'
  import { join, leaf, parent, within } from '../lib/places'
  import Modal from './Modal.svelte'
  import PasskeySetting from './PasskeySetting.svelte'
  import MoveDialog from './MoveDialog.svelte'
  import PairDialog from './PairDialog.svelte'
  import PairsDialog from './PairsDialog.svelte'
  import AgentsDialog from './AgentsDialog.svelte'
  import AgentSetup from './AgentSetup.svelte'
  import Generator from './Generator.svelte'
  import SendsDialog from './SendsDialog.svelte'
  import HealthDialog from './HealthDialog.svelte'
  import PortableDialog from './PortableDialog.svelte'
  import BrowserDialog from './BrowserDialog.svelte'
  import DupesDialog from './DupesDialog.svelte'
  import HelloDialog from './HelloDialog.svelte'
  import UpdateDialog from './UpdateDialog.svelte'
  import ShortcutSetting from './ShortcutSetting.svelte'
  import StartSetting from './StartSetting.svelte'
  const d = $derived(store.dialog)
  const close = () => { store.dialog = null }
  let name = $state(''), email = $state(''), server = $state('bitwarden.com'), own = $state(''), engine = $state<Engine>('rbw'), tried = $state(false), failed = $state('')
  let into = $state<string | null>(null)
  $effect(() => { if (d?.kind !== 'movePlace') { into = null } })
  const mailOk = $derived(/^\S+@\S+\.\S+$/.test(email))
  async function add(e: Event) { e.preventDefault(); tried = true; if (!mailOk) return; const n = name.trim() || email.split('@')[1]; failed = (await store.addAccount(n, email.trim(), server === 'own' ? own : server, engine)) ?? ''; if (failed) return; close(); name = email = ''; tried = false }
  const keys: { title: string; list: [string, string[][]][] }[] = [
    { title: 'Find', list: [['Search all vaults', [['Ctrl', 'K']]], ['Search in this place', [['Ctrl', 'F']]], ['Widen the search by one stop', [['Alt', '↑']]], ['Same search, all vaults', [['Ctrl', 'Shift', 'F']]]] },
    { title: 'Copy', list: [['Password', [['Ctrl', 'P'], ['Enter']]], ['Username', [['Ctrl', 'U']]], ['One-time code', [['Ctrl', 'Shift', 'C']]]] },
    { title: 'Items', list: [['New item', [['Ctrl', 'N']]], ['Open the website', [['Ctrl', 'O']]], ['Edit', [['Ctrl', 'E'], ['F2']]], ['Save while editing', [['Ctrl', 'S']]], ['Move or share', [['Ctrl', 'M']]], ['Move to trash', [['Del']]], ['Password and username generator', [['Ctrl', 'G']]]] },
    { title: 'Select', list: [['One item', [['Space'], ['Ctrl', 'Click']]], ['A range', [['Shift', 'Click']]], ['Everything shown', [['Ctrl', 'A']]], ['Clear the selection', [['Esc']]]] },
    { title: 'Folders and collections', list: [['Open or close', [['→'], ['←']]], ['Rename', [['F2']]], ['Delete', [['Del']]]] },
    { title: 'Anywhere', list: [...(store.real && store.prefs.quick ? [['Quick search over any app', [store.prefs.quick.split('+')]] as [string, string[][]]] : []), ['Undo', [['Ctrl', 'Z']]], ['Lock all vaults', [['Ctrl', 'L']]], ['Show this list', [['?']]]] },
  ]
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
{:else if d?.kind === 'pairs'}<PairsDialog />
{:else if d?.kind === 'agents'}<AgentsDialog />
{:else if d?.kind === 'sends'}<SendsDialog />
{:else if d?.kind === 'health'}<HealthDialog />
{:else if d?.kind === 'portable'}<PortableDialog />
{:else if d?.kind === 'browser'}<BrowserDialog />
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
{:else if d?.kind === 'settings'}
  {@const save = () => store.savePrefs()}
  <Modal title="Settings" onclose={close} width={500}>
    <h3>Look</h3>
    <label class="set"><span>Theme</span><select bind:value={store.prefs.theme} onchange={save}><option value="system">Match Windows</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
    <label class="set"><span>Compact rows</span><input type="checkbox" bind:checked={store.prefs.compact} onchange={save} /></label>
    <h3>Security</h3>
    <label class="set"><span>Clear clipboard after</span><select bind:value={store.prefs.clearAfter} onchange={save}><option value={10}>10 seconds</option><option value={30}>30 seconds</option><option value={60}>1 minute</option><option value={0}>Never</option></select></label>
    <label class="set"><span>Lock all vaults when idle for</span><select bind:value={store.prefs.lockAfter} onchange={save}><option value={5}>5 minutes</option><option value={15}>15 minutes</option><option value={60}>1 hour</option><option value={0}>Never</option></select></label>
    {#if store.real}{#each store.accounts.filter((a) => a.engine === 'rbw') as a (a.id)}<label class="set"><span>Unlock {a.name} with Windows Hello</span><input type="checkbox" checked={store.hello.includes(a.id)} onchange={async (e) => { const el = e.currentTarget; if (el.checked) { el.checked = false; store.dialog = { kind: 'hello', acc: a.id } } else { const bad = await store.setHello(a.id, null); if (bad) store.say(bad) } }} /></label>{/each}{/if}
    {#if store.native}<h3>App</h3><label class="set"><span>Keep running in the tray when closed</span><input type="checkbox" bind:checked={store.prefs.tray} onchange={save} /></label><StartSetting />{/if}
    {#if store.real}<ShortcutSetting />
    <label class="set"><span>Type into other apps as</span><select bind:value={store.prefs.typeAs} onchange={save}><option value="keys">Key presses</option><option value="text">Characters</option></select></label>
    <p class="mut">Key presses work in remote desktops and virtual machines. Characters suit other keyboard layouts.</p>
    <label class="set"><span>Check GitHub daily for a new version</span><input type="checkbox" bind:checked={store.prefs.updates} onchange={() => { save(); void store.lookForUpdate() }} /></label>{/if}
    {#if store.real}<h3>Vaults</h3>{#each store.accounts as a (a.id)}<label class="set"><span>{a.name} opens with</span><select value={a.engine} onchange={(e) => store.setEngine(a.id, e.currentTarget.value as Engine)}><option value="rbw">rbw: can make changes</option><option value="bw">bw: read-only</option></select></label>{/each}{/if}
    {#if store.real}<div class="set"><span>Folder sync between vaults</span><button class="btn" onclick={() => (store.dialog = { kind: 'pairs' })}>{store.pairs.length ? `Show ${store.pairs.length}` : 'Show'}</button></div><div class="set"><span>Duplicate logins</span><button class="btn" onclick={() => (store.dialog = { kind: 'dupes' })}>Find</button></div><div class="set"><span>Import and export</span><button class="btn" onclick={() => (store.dialog = { kind: 'portable' })}>Open</button></div><h3>Connections</h3><div class="set"><span>Agent access</span><button class="btn" onclick={() => (store.dialog = { kind: 'agents' })}>{store.agents?.on ? 'On' : 'Set up'}</button></div><div class="set"><span>Browser filling</span><button class="btn" onclick={() => (store.dialog = { kind: 'browser' })}>Set up</button></div><PasskeySetting />{/if}
    <h3>Help</h3>
    <div class="set"><span>Keyboard shortcuts</span><button class="btn" onclick={() => (store.dialog = { kind: 'shortcuts' })}>Show</button></div>
    {#if store.native}<div class="set"><span>{store.real ? 'Demo data' : 'You are looking at demo data'}</span><button class="btn" onclick={() => store.setDemo(store.real)}>{store.real ? 'Open the demo' : 'Go to my vaults'}</button></div>{/if}
    {#if !store.real}<div class="set"><span>Demo changes</span><button class="btn" onclick={() => store.reset()}>Reset</button></div>{/if}
  </Modal>
{:else if d?.kind === 'shortcuts'}
  <Modal title="Keyboard shortcuts" onclose={close} width={760}>
    <div class="ks">{#each keys as g}<section><h3>{g.title}</h3><dl>{#each g.list as [l, ways]}<div><dt>{l}</dt><dd>{#each ways as w, n}{#if n}<span class="mut">or</span>{/if}<span class="kb">{#each w as k}<kbd>{k}</kbd>{/each}</span>{/each}</dd></div>{/each}</dl></section>{/each}</div>
    <p class="mut">Press <kbd>?</kbd> anytime to open this list.</p>
  </Modal>
{/if}
<style>
  p { max-width: 65ch; } form { display: grid; gap: 14px; } .ch { list-style: none; padding: 0; border: 1px solid var(--line); border-radius: 6px; max-height: 280px; overflow: auto; } .ch li { display: grid; grid-template-columns: minmax(0, 1fr) 16px minmax(0, 1fr); gap: 10px; align-items: center; padding: 8px 12px; overflow-wrap: anywhere; } .ch li + li { border-top: 1px solid var(--line); } .ch span { color: var(--mut); }
  h3:not(:first-child) { padding-top: 10px; } .ks h3 { padding-top: 0; }
  .set { display: flex; justify-content: space-between; align-items: center; min-height: 36px; gap: 16px; } .set select { width: 170px; } .ks { columns: 2; column-gap: 36px; } .ks section { break-inside: avoid; padding-bottom: 18px; } h3 { font-size: 15px; padding-bottom: 4px; } dl { margin: 0; } dl div { display: flex; justify-content: space-between; align-items: center; gap: 12px; min-height: 32px; } dd { margin: 0; display: flex; align-items: center; gap: 7px; white-space: nowrap; } .kb { display: flex; gap: 3px; }
  kbd { font: 600 12px/1 ui-monospace, 'Cascadia Mono', Consolas, monospace; min-width: 22px; text-align: center; padding: 4px 6px; border: 1px solid var(--field-line); border-radius: 4px; background: var(--bar); color: var(--fg); }
  @media (max-width: 720px) { .ks { columns: 1; } }
</style>
