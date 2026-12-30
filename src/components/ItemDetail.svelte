<script lang="ts">
  import { Pencil, Star, FolderInput, Trash2, Copy, Eye, EyeOff, RotateCcw, ExternalLink, ArrowLeft, Download, Paperclip, LockOpen, Archive, ArchiveRestore, Keyboard } from '@lucide/svelte'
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
  let past = $state(false), again = $state(''), wrong = $state(''), opening = $state(false), dropping = $state('')
  // a refresh of the vault brings new objects for the same items, which must not hide or close anything
  const same = $derived(`${item.acc}:${item.id}`), version = $derived(`${same}:${item.changed}:${item.opened}`)
  $effect(() => { void same; past = false; again = wrong = dropping = '' })
  // an item that closes takes its values with it
  $effect(() => { void version; shown = {} })
  async function open(e: Event) {
    e.preventDefault()
    if (opening) return
    if (!again) { wrong = 'Enter your master password.'; return }
    opening = true; wrong = ''
    wrong = (await store.openItem(item, again)) ?? ''
    again = ''; opening = false
  }
  const size = (n: number) => (n < 1024 ? `${n} bytes` : n < 1048576 ? `${Math.round(n / 1024)} KB` : `${(n / 1048576).toFixed(1)} MB`)
  const files = $derived(item.fileList ?? [])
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
      {#if store.canType(item)}<button class="icon" aria-label="Type into another app" title="Type into another app" onclick={(e) => { const b = e.currentTarget.getBoundingClientRect(); store.typeMenu(b.left, b.bottom + 4, item) }}><Keyboard size={18} /></button>{/if}
      <button class="icon" aria-label={item.archived ? 'Move out of the archive' : 'Archive'} title={item.archived ? 'Move out of the archive' : 'Archive'} onclick={() => store.archive([item.id], !item.archived)}>{#if item.archived}<ArchiveRestore size={17} />{:else}<Archive size={17} />{/if}</button>
      <button class="icon" disabled={!store.canChange(item)} aria-label="Move to trash" title="Move to trash" onclick={() => store.trash([item.id])}><Trash2 size={17} /></button>
    {/if}
  </div>
  {#if item.opened}<p class="mut ro">Open until you select another item, or save a change.</p>
  {:else if item.reprompt && store.canWrite(item.acc)}<form class="ask" onsubmit={open}><label class="f"><span>Master password for {a.name}</span><input type="password" bind:value={again} autocomplete="off" disabled={opening} aria-invalid={!!wrong} /></label><button class="btn" disabled={opening}><LockOpen size={15} />{opening ? 'Opening…' : 'Open'}</button>{#if wrong}<p class="err" role="alert">{wrong}</p>{:else}<p class="mut">This item asks for it again before showing or changing anything hidden.</p>{/if}</form>
  {:else if item.reprompt}<p class="mut ro">This item asks for your master password again. Switch this vault to rbw in Settings to open it here.</p>{/if}
  {#if store.canWrite(item.acc) && !item.reprompt && item.fixed}<p class="mut ro">{item.fixed}</p>
  {:else if store.canWrite(item.acc) && !store.canChange(item)}<p class="mut ro">View only. The collection's owner controls changes.</p>{/if}
  {#if store.agents?.on && !item.deleted && store.sharedWithAgents(item)}<p class="mut ro">Agents can ask to use this item.</p>{/if}
  {#if item.files && !store.canWrite(item.acc)}<p class="mut ro">Has {s(item.files, 'attached file')}. Switch this vault to rbw in Settings to open {item.files === 1 ? 'it' : 'them'} here.</p>{/if}
  <div class="fields">
    {#each TYPE_FIELDS[item.type] as f}{#if item.data[f.key]}{@render field(f.key, f.label, item.data[f.key], f.hidden, f.mono)}{/if}{/each}
    {#each item.passkeyList ?? [] as k (k.id)}<div class="fd"><div class="tx"><span class="lab">Passkey</span><div class="val">{k.site}</div>
        {#if dropping === 'pk:' + k.id}<span class="mut">Deletes it from this login for good. Make sure you can sign in to {k.site} another way.</span>{:else if k.user || k.added}<span class="mut">{[k.user, k.added ? `added ${date(Date.parse(k.added))}` : ''].filter(Boolean).join(', ')}</span>{/if}</div>
      <div class="ac">{#if dropping === 'pk:' + k.id}<button class="btn" onclick={() => (dropping = '')}>Cancel</button><button class="btn danger" disabled={store.saving} onclick={() => { dropping = ''; void store.removePasskey(item, k.id, k.site) }}>Delete passkey</button>
        {:else if store.real && edit && !item.deleted}<button class="icon" aria-label="Delete passkey for {k.site}" title="Delete passkey" onclick={() => (dropping = 'pk:' + k.id)}><Trash2 size={16} /></button>{/if}</div></div>
    {:else}{#if item.passkeys}<div class="fd"><div class="tx"><span class="lab">{item.passkeys === 1 ? 'Passkey' : 'Passkeys'}</span><div class="val">Saved in this item</div></div></div>{/if}{/each}
    {#each item.uris.filter(Boolean) as u}<div class="fd"><div class="tx"><span class="lab">Website</span><div class="val">{u.replace(/^https?:\/\//, '')}</div></div><div class="ac">{#if webUrl(u)}<button class="btn" aria-label="Open website" title={webUrl(u)} onclick={() => store.visit(item, u)}><ExternalLink size={15} />Open</button>{/if}<button class="btn" aria-label="Copy website" onclick={() => store.copy(u, 'Website', item.name)}><Copy size={15} />Copy</button></div></div>{/each}
    {#each item.fields as f, n}{@render field('field:' + n, f.name, f.kind === 2 ? (f.value === 'true' ? 'Yes' : 'No') : f.kind === 3 ? 'Filled from another value in this item' : f.value, f.hidden)}{/each}
    {#if item.notes}<div class="fd"><div class="tx"><span class="lab">Notes</span><div class="val notes">{item.notes}</div></div></div>{/if}
  </div>
  {#if store.real && store.canWrite(item.acc) && (files.length || (edit && !item.deleted))}<section class="files">
    {#each files as f (f.id)}<div class="fd"><Paperclip size={16} /><div class="tx"><div class="val">{f.name}</div><span class="mut">{f.old ? 'Stored in an old format. Open it in Bitwarden.' : size(f.size)}</span></div>
      <div class="ac">{#if dropping === f.id}<span class="mut">No undo.</span><button class="btn" onclick={() => (dropping = '')}>Cancel</button><button class="btn danger" disabled={store.saving} onclick={() => { dropping = ''; void store.removeFile(item, f.id, f.name) }}>Delete file</button>
        {:else}{#if edit && !item.deleted}<button class="icon" aria-label="Delete {f.name}" title="Delete" onclick={() => (dropping = f.id)}><Trash2 size={16} /></button>{/if}<button class="btn" disabled={f.old || (item.reprompt && !item.opened)} aria-label="Save {f.name}" onclick={() => store.saveFile(item, f.id)}><Download size={15} />Save</button>{/if}</div></div>{/each}
    {#if edit && !item.deleted}<button class="btn attach" disabled={store.saving} onclick={() => store.addFile(item)}><Paperclip size={15} />Attach a file</button>{#if !item.org && !store.premium[item.acc]}<p class="mut">Bitwarden stores files only for accounts with Premium.</p>{/if}{/if}
  </section>{/if}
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
  .ask { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 8px; align-items: end; margin-top: 16px; } .ask p { grid-column: 1 / -1; } .files { padding-top: 14px; display: grid; } .files .fd { border-bottom: 0; min-height: 52px; padding: 6px 0; } .files .fd > :global(svg) { color: var(--mut); } .attach { justify-self: start; margin-top: 6px; } .files p { font-size: 13px; margin-top: 6px; }
  .dates { margin-top: 16px; font-size: 13px; } .link { text-decoration: underline; text-underline-offset: 3px; color: var(--fg); }
  @media (max-width: 900px) { .back { display: inline-flex; } }
</style>
