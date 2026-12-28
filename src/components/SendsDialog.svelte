<script lang="ts">
  import { Copy, FileText, Paperclip, Pencil, Plus, Trash2 } from '@lucide/svelte'
  import { store, s } from '../lib/store.svelte'
  import { live } from '../lib/live'
  import type { Send } from '../lib/types'
  import Modal from './Modal.svelte'
  /** Bitwarden stores 1,000 encrypted characters, which leaves room for this many bytes. */
  const MOST = 687
  const writable = $derived(store.unlocked.filter((a) => store.canWrite(a.id)))
  let form = $state<{ old: Send | null; acc: string; file: boolean; name: string; text: string; hidden: boolean; notes: string; days: string; max: string; lock: string; password: string; hideEmail: boolean; disabled: boolean } | null>(null)
  let picked = $state<{ name: string; size: number } | null>(null), error = $state(''), busy = $state(false), dropping = $state('')
  const bytes = $derived(form ? new TextEncoder().encode(form.text).length : 0)
  const DAYS = [['0.0417', '1 hour'], ['1', '1 day'], ['2', '2 days'], ['3', '3 days'], ['7', '7 days'], ['14', '14 days'], ['30', '30 days']]
  const list = $derived([...store.sends].sort((a, b) => a.deletionDate.localeCompare(b.deletionDate)))
  const day = (t: string) => new Date(t).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })
  const ended = (x: Send) => x.disabled ? 'Turned off' : x.expirationDate && Date.parse(x.expirationDate) < Date.now() ? 'Expired' : x.maxAccessCount && x.accessCount >= x.maxAccessCount ? 'Opened as often as allowed' : ''
  const status = (x: Send) => [ended(x), `Opened ${x.accessCount}${x.maxAccessCount ? ` of ${x.maxAccessCount}` : ''} ${(x.maxAccessCount ?? x.accessCount) === 1 ? 'time' : 'times'}`, x.hasPassword && 'has a password', `deleted ${day(x.deletionDate)}`].filter(Boolean).join(', ')
  function add() { const a = store.scopeAcc(store.scope); error = ''; picked = null; form = { old: null, acc: writable.find((x) => x.id === a?.id)?.id ?? writable[0].id, file: false, name: '', text: '', hidden: false, notes: '', days: '7', max: '', lock: '', password: '', hideEmail: false, disabled: false } }
  async function edit(x: Send) {
    error = ''; picked = null
    try { form = { old: x, acc: x.acc, file: !!x.file, name: x.name, text: x.file ? '' : await live.sendText(x), hidden: x.hidden, notes: x.notes ?? '', days: '', max: x.maxAccessCount ? String(x.maxAccessCount) : '', lock: x.hasPassword ? 'keep' : '', password: '', hideEmail: x.hideEmail, disabled: x.disabled } } catch (e) { store.say(String(e)) }
  }
  async function pick() { error = ''; try { picked = (await live.sendPick()) ?? picked; if (form && picked && !form.name) form.name = picked.name } catch (e) { error = String(e) } }
  async function save(e: Event) {
    e.preventDefault()
    const f = form
    if (!f || busy) return
    const max = f.max === '' || f.max === null ? null : Number(f.max)
    error = !f.name.trim() ? 'Give it a name. The people you send it to see it.' : f.file && !f.old && !picked ? 'Choose a file.' : !f.file && !f.text ? 'Enter the text to send.' : !f.file && bytes > MOST ? `The text is ${s(bytes - MOST, 'character')} too long for Bitwarden.` : max !== null && !(Number.isInteger(max) && max > 0) ? 'The limit has to be a whole number.' : f.lock === 'new' && !f.password ? 'Enter a password, or choose no password.' : ''
    if (error) return
    busy = true
    const deletes = f.days ? new Date(Date.now() + Number(f.days) * 86400000).toISOString() : f.old!.deletionDate
    error = (await store.saveSend(f.acc, f.old, { name: f.name.trim(), notes: f.notes, ...(f.file ? {} : { text: f.text }), hidden: f.hidden, maxAccess: max, expires: f.old?.expirationDate ?? null, deletes, ...(f.lock === 'keep' ? {} : { password: f.lock === 'new' ? f.password : '' }), disabled: f.disabled, hideEmail: f.hideEmail }, f.file && !f.old)) ?? ''
    busy = false
    if (!error) form = null
  }
</script>
{#if form}
  <Modal title={form.old ? `Edit ${form.old.name}` : 'New Send'} onclose={() => (form = null)} width={520}>
    <form id="send" onsubmit={save} oninput={() => (error = '')} novalidate>
      {#if !form.old}<div class="two"><label class="f"><span>What to send</span><select value={form.file ? 'file' : 'text'} onchange={(e) => (form!.file = e.currentTarget.value === 'file')}><option value="text">Text</option><option value="file">A file</option></select></label>
        <label class="f"><span>From</span><select bind:value={form.acc}>{#each writable as a}<option value={a.id}>{a.name}</option>{/each}</select></label></div>{/if}
      {#if form.file && !form.old && !store.premium[form.acc]}<p>Bitwarden only lets accounts with Premium send files. {store.acc(form.acc).name} can send text.</p>
      {:else}
        <label class="f"><span>Name</span><input bind:value={form.name} /></label>
        {#if form.file}{#if !form.old}<div class="line"><button type="button" class="btn" onclick={pick}><Paperclip size={15} />Choose a file</button><span class="cut">{picked?.name ?? 'Nothing chosen yet'}</span></div>{/if}
        {:else}<label class="f"><span>Text</span><textarea bind:value={form.text} aria-invalid={bytes > MOST} spellcheck="false"></textarea><small class:err={bytes > MOST} class="mut">{bytes} of {MOST}</small></label>
          <label class="ck"><input type="checkbox" bind:checked={form.hidden} />Hide the text until the reader asks to see it</label>{/if}
        <div class="two"><label class="f"><span>Delete after</span><select bind:value={form.days}>{#if form.old}<option value="">{day(form.old.deletionDate)}</option>{/if}{#each DAYS as [v, l]}<option value={v}>{l}{form.old ? ' from now' : ''}</option>{/each}</select></label>
          <label class="f"><span>Can be opened</span><input type="number" min="1" bind:value={form.max} placeholder="Any number of times" /></label></div>
        <label class="f"><span>Password</span><select bind:value={form.lock}><option value="">No password</option>{#if form.old?.hasPassword}<option value="keep">Keep the current one</option>{/if}<option value="new">{form.old?.hasPassword ? 'Set a new one' : 'Ask for a password'}</option></select></label>
        {#if form.lock === 'new'}<label class="f"><span>Password to open it</span><input type="password" bind:value={form.password} autocomplete="off" /></label><p class="mut">Tell it to the reader another way than the link.</p>{/if}
        <label class="f"><span>Note for yourself</span><input bind:value={form.notes} /></label>
        <label class="ck"><input type="checkbox" bind:checked={form.hideEmail} />Hide my email address from the reader</label>
        {#if form.old}<label class="ck"><input type="checkbox" bind:checked={form.disabled} />Turn the link off for now</label>{/if}
      {/if}
      {#if error}<p class="err" role="alert">{error}</p>{/if}
    </form>
    {#snippet footer()}<button class="btn" onclick={() => (form = null)}>Cancel</button><button class="btn primary" form="send" disabled={busy || (form!.file && !form!.old && !store.premium[form!.acc])}>{busy ? 'Saving…' : form!.old ? 'Save' : 'Create and copy link'}</button>{/snippet}
  </Modal>
{:else}
  <Modal title="Send" onclose={() => (store.dialog = null)} width={620}>
    <p>Share text or a file through a link that stops working on its own. Anyone with the link can open it.</p>
    {#if !writable.length}<p class="mut">Unlock a vault that opens with rbw to use Send.</p>{:else}<button class="btn primary new" onclick={add}><Plus size={15} />New Send</button>{/if}
    {#if list.length}<ul>{#each list as x (x.id)}<li>
      <span class="ic">{#if x.file}<Paperclip size={17} />{:else}<FileText size={17} />{/if}</span>
      <span class="tx"><b class="cut">{x.name}</b><span class="mut">{status(x)}{store.unlocked.length > 1 ? `, ${store.acc(x.acc).name}` : ''}</span></span>
      {#if dropping === x.id}<button class="btn" onclick={() => (dropping = '')}>Cancel</button><button class="btn danger" disabled={store.saving} onclick={() => { dropping = ''; void store.removeSend(x) }}>Delete Send</button>
      {:else}<button class="btn" onclick={() => store.copySend(x.acc, x.id)}><Copy size={15} />Copy link</button>{#if !x.byEmail}<button class="icon" aria-label="Edit {x.name}" title="Edit" onclick={() => edit(x)}><Pencil size={16} /></button>{/if}<button class="icon" aria-label="Delete {x.name}" title="Delete" onclick={() => (dropping = x.id)}><Trash2 size={16} /></button>{/if}
    </li>{/each}</ul>{:else if writable.length}<p class="mut">You have no active Sends.</p>{/if}
  </Modal>
{/if}
<style>
  p { max-width: 65ch; } form { display: grid; gap: 14px; } .two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; } .line { display: flex; gap: 10px; align-items: center; min-width: 0; } .ck { display: flex; gap: 9px; align-items: center; } small { font-size: 12.5px; justify-self: end; } .new { justify-self: start; }
  ul { list-style: none; padding: 0; border-top: 1px solid var(--line); } li { display: flex; align-items: center; gap: 8px; padding: 10px 0; border-bottom: 1px solid var(--line); } .tx { flex: 1; min-width: 0; display: grid; } .tx .mut { font-size: 13px; } .ic { color: var(--mut); padding-right: 4px; }
</style>
