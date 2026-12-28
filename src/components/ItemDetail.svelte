<script lang="ts">
  import { Pencil, Star, FolderInput, Trash2, Copy, Eye, EyeOff, RotateCcw, ExternalLink, ArrowLeft } from '@lucide/svelte'
  import { store, ago, s } from '../lib/store.svelte'
  import { HELD, live } from '../lib/live'
  import { TYPE_FIELDS, TYPE_LABEL, type Item, type Scope } from '../lib/types'
  import { webUrl } from '../lib/web'
  import TypeIcon from './TypeIcon.svelte'
  import Secret from './Secret.svelte'
  import Code from './Code.svelte'
  let { item }: { item: Item } = $props()
  let shown = $state<Record<string, string>>({})
  /** Fetches a held value only when it is shown, and forgets it when hidden. */
  async function toggle(key: string, value: string) {
    if (key in shown) { delete shown[key]; return }
    const i = item
    try { const v = value === HELD ? await live.reveal(i, key) : value; if (i.id === item.id) shown[key] = v } catch (e) { store.say(String(e)) }
  }
  let past = $state(false)
  $effect(() => { void item.id; shown = {}; past = false })
  const a = $derived(store.acc(item.acc))
  const spots = $derived.by(() => {
    const out: { scope: Scope; text: string }[] = []
    for (const id of [item.folder, ...item.cols]) { const p = id && store.placeById.get(id); if (p) out.push({ scope: { kind: 'place', place: p.kind, owner: p.owner, path: p.path }, text: `${p.kind === 'col' ? store.org(p.owner).name : a.name} / ${p.path.replaceAll('/', ' / ')}` }) }
    if (!out.length) out.push({ scope: item.org ? { kind: 'org', org: item.org } : { kind: 'nofolder', acc: item.acc }, text: item.org ? `${store.org(item.org).name} / No collection` : `${a.name} / No folder` })
    return out
  })
  const date = (t: number) => new Date(t).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' })
  const edit = $derived(store.canEdit(item))
</script>

{#snippet field(key: string, label: string, value: string, hidden = false, mono = false)}
  <div class="fd"><div class="tx"><span class="lab">{label}</span>
      {#if key === 'totp'}<div><Code secret={value} {item} /></div>
      {:else if hidden && !(key in shown)}<div class="dots" aria-label="Hidden">••••••••••••</div>
      {:else if hidden}<div><Secret value={shown[key]} /></div>
      {:else}<div class="val" class:mono>{value}</div>{/if}</div>
    <div class="ac">
      {#if hidden && key !== 'totp'}<button class="icon" aria-label="{key in shown ? 'Hide' : 'Show'} {label.toLowerCase()}" title={key in shown ? 'Hide' : 'Show'} onclick={() => toggle(key, value)}>{#if key in shown}<EyeOff size={17} />{:else}<Eye size={17} />{/if}</button>{/if}
      <button class="btn" aria-label="Copy {label.toLowerCase()}" onclick={() => (key === 'totp' ? store.copyField(item, 'totp') : value === HELD ? store.copyHeld(item, key, label) : store.copy(value, label, item.name))}><Copy size={15} />Copy</button>
    </div></div>
{/snippet}

<article data-line={a.line}>
  <button class="btn back" onclick={() => (store.active = null)}><ArrowLeft size={16} />Back</button>
  <header><span class="ty"><TypeIcon type={item.type} size={22} /></span><h2>{item.name || 'Untitled'}</h2></header>
  <div class="spots">{#each spots as p}<button onclick={() => store.go(p.scope)} title="Go to this place"><span class="disc"></span><span>{p.text}</span></button>{/each}</div>
  <div class="bar">
    {#if !store.canWrite(item.acc)}<span class="mut">{item.deleted ? 'In the trash. ' : item.archived ? 'Archived. ' : ''}Read-only through bw. You can switch this vault to rbw in Settings.</span>
    {:else if item.deleted}
      <button class="btn primary" onclick={() => store.restore([item.id])}><RotateCcw size={15} />Restore</button><button class="btn danger" onclick={() => (store.dialog = { kind: 'purge', ids: [item.id] })}><Trash2 size={15} />Delete forever</button>
    {:else}
      <button class="btn" disabled={!edit} title="Ctrl+E" onclick={() => store.editItem(item)}><Pencil size={15} />Edit</button>
      <button class="btn" title="Ctrl+M" onclick={() => store.askMove([item.id])}><FolderInput size={15} />Move or share</button>
      <button class="icon" class:fav={item.fav} aria-pressed={item.fav} aria-label="Favorite" title={item.fav ? 'Remove from favorites' : 'Add to favorites'} onclick={() => store.favorite([item.id])}><Star size={18} fill={item.fav ? 'currentColor' : 'none'} /></button>
      <button class="icon" disabled={!store.canChange(item)} aria-label="Move to trash" title="Move to trash" onclick={() => store.trash([item.id])}><Trash2 size={17} /></button>
    {/if}
  </div>
  {#if item.reprompt}<p class="mut ro">This item asks for your master password again before showing hidden values. That isn't supported here yet, so open it in Bitwarden.</p>{/if}
  {#if store.canWrite(item.acc) && !item.reprompt && item.fixed}<p class="mut ro">{item.fixed}</p>
  {:else if store.canWrite(item.acc) && !store.canChange(item)}<p class="mut ro">View only. The collection's owner controls changes.</p>{/if}
  {#if store.agents?.on && !item.deleted && store.sharedWithAgents(item)}<p class="mut ro">Agents can ask to use this item.</p>{/if}
  {#if item.files}<p class="mut ro">Has {s(item.files, 'attached file')}. Open {item.files === 1 ? 'it' : 'them'} in Bitwarden. Editing here leaves {item.files === 1 ? 'it' : 'them'} in place.</p>{/if}
  <div class="fields">
    {#each TYPE_FIELDS[item.type] as f}{#if item.data[f.key]}{@render field(f.key, f.label, item.data[f.key], f.hidden, f.mono)}{/if}{/each}
    {#if item.passkeys}<div class="fd"><div class="tx"><span class="lab">{item.passkeys === 1 ? 'Passkey' : 'Passkeys'}</span><div class="val">{item.passkeySites?.join(', ') || 'Saved in this item'}</div></div></div>{/if}
    {#each item.uris.filter(Boolean) as u}<div class="fd"><div class="tx"><span class="lab">Website</span><div class="val">{u.replace(/^https?:\/\//, '')}</div></div><div class="ac">{#if webUrl(u)}<button class="btn" aria-label="Open website" title={webUrl(u)} onclick={() => store.visit(item, u)}><ExternalLink size={15} />Open</button>{/if}<button class="btn" aria-label="Copy website" onclick={() => store.copy(u, 'Website', item.name)}><Copy size={15} />Copy</button></div></div>{/each}
    {#each item.fields as f, n}{@render field('field:' + n, f.name, f.kind === 2 ? (f.value === 'true' ? 'Yes' : 'No') : f.kind === 3 ? 'Filled from another value in this item' : f.value, f.hidden)}{/each}
    {#if item.notes}<div class="fd"><div class="tx"><span class="lab">Notes</span><div class="val notes">{item.notes}</div></div></div>{/if}
  </div>
  <p class="mut dates">Changed {ago(item.changed) === 'now' ? 'just now' : date(item.changed)}. Added {date(item.created)}.
    {#if item.history.length}<button class="link" aria-expanded={past} onclick={() => (past = !past)}>{past ? 'Hide' : 'Show'} old passwords ({item.history.length})</button>{/if}</p>
  {#if past}{#each item.history as h, n}{@render field('history:' + n, `Used until ${date(h.until)}`, h.value, true, true)}{/each}{/if}
</article>
<style>
  article { padding: 22px 22px 40px; } .back { display: none; margin-bottom: 14px; }
  header { display: flex; gap: 11px; align-items: flex-start; } h2 { font-size: 23px; letter-spacing: -.01em; overflow-wrap: anywhere; user-select: text; } .ty { padding-top: 3px; color: var(--l); }
  .spots { display: grid; gap: 4px; margin: 10px 0 16px; justify-items: start; } .spots button { display: flex; gap: 9px; text-align: left; color: var(--mut); border-radius: 4px; } .spots button:hover span:last-child { text-decoration: underline; text-underline-offset: 3px; color: var(--fg); } .spots .disc { margin-top: 3px; }
  .bar { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; } .bar .btn { margin-right: 2px; } .fav { color: var(--orange); }
  .ro { margin-top: 12px; }
  .fields { margin-top: 20px; border-top: 1px solid var(--line); } .fd { display: flex; align-items: center; gap: 10px; padding: 11px 0; border-bottom: 1px solid var(--line); min-height: 62px; } .tx { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .val { overflow-wrap: anywhere; user-select: text; white-space: pre-line; font-size: 15px; } .val.mono { font-size: 13px; } .notes { max-width: 65ch; font-size: 14px; } .dots { letter-spacing: 2px; color: var(--mut); } .ac { display: flex; align-items: center; gap: 4px; align-self: center; }
  .dates { margin-top: 16px; font-size: 13px; } .link { text-decoration: underline; text-underline-offset: 3px; color: var(--fg); }
  @media (max-width: 900px) { .back { display: inline-flex; } }
</style>
