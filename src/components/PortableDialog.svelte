<script lang="ts">
  import { onDestroy } from 'svelte'
  import { store, s } from '../lib/store.svelte'
  import { live, type ExportKind, type Preview } from '../lib/live'
  import Modal from './Modal.svelte'
  const open = $derived(store.unlocked.filter((a) => store.canWrite(a.id)))
  let tab = $state<'export' | 'import'>('import'), acc = $state(''), how = $state<ExportKind>('protected'), master = $state(''), pass = $state(''), pass2 = $state(''), busy = $state(false), error = $state(''), done = $state('')
  let look = $state<Preview | null>(null), sealed = $state(''), doubles = $state(false)
  const id = $derived(open.some((a) => a.id === acc) ? acc : open[0]?.id ?? '')
  const add = $derived(look ? look.total - (doubles ? 0 : look.doubles) : 0)
  onDestroy(() => void live.importCancel())
  async function run(f: () => Promise<void>) { if (busy) return; busy = true; error = done = ''; try { await f() } catch (e) { error = String(e) } busy = false }
  const save = (e: Event) => { e.preventDefault(); void run(async () => {
    if (!master) throw 'Enter your master password.'
    if (how === 'protected' && !pass) throw 'Choose a password for the file.'
    if (how === 'protected' && pass !== pass2) throw "The two file passwords don't match."
    const p = master; master = ''
    const r = await live.exportVault(id, how, p, how === 'protected' ? pass : '')
    if (!r) return
    pass = pass2 = ''
    done = `${s(r.items, 'item')} saved to ${r.name}.${r.left ? ` ${s(r.left, 'item')} left out, because ${how === 'csv' ? 'CSV only has room for logins and notes' : r.left === 1 ? "it couldn't be read" : "they couldn't be read"}.` : ''}`
  }) }
  const read = () => run(async () => { look = (await live.importRead(id)) ?? look; sealed = '' })
  const unseal = (e: Event) => { e.preventDefault(); void run(async () => { const p = sealed; sealed = ''; look = await live.importUnlock(id, p) }) }
  const bring = () => run(async () => { const e = await store.runImport(id, doubles); if (e) throw e; store.dialog = null })
  function other(to: string) { acc = to; look = null; error = done = ''; void live.importCancel() }
</script>
<Modal title="Import and export" onclose={() => (store.dialog = null)} width={520}>
  {#if !open.length}<p>Unlock a vault that opens with rbw first.</p>
  {:else}
    <div class="tabs" role="radiogroup" aria-label="Direction">{#each [['import', 'Import'], ['export', 'Export']] as const as [k, l]}<label class:on={tab === k}><input class="vh" type="radio" name="direction" checked={tab === k} onchange={() => { tab = k; error = done = '' }} />{l}</label>{/each}</div>
    <label class="f"><span>{tab === 'import' ? 'Add to' : 'Vault'}</span><select value={id} disabled={busy} onchange={(e) => other(e.currentTarget.value)}>{#each open as a}<option value={a.id}>{a.name}</option>{/each}</select></label>
    {#if tab === 'export'}
      <form id="out" onsubmit={save}>
        <label class="f"><span>Format</span><select bind:value={how} disabled={busy}><option value="protected">JSON with a password (safest)</option><option value="json">JSON, readable by anyone</option><option value="csv">CSV, readable by anyone</option></select></label>
        {#if how === 'protected'}<div class="two"><label class="f"><span>Password for the file</span><input type="password" bind:value={pass} autocomplete="off" disabled={busy} /></label><label class="f"><span>The same again</span><input type="password" bind:value={pass2} autocomplete="off" disabled={busy} /></label></div><p class="mut">Bitwarden's own apps can import this file too. Without its password it can't be opened.</p>
        {:else}<p class="err">Every password in this file can be read by anyone who gets it. Delete it as soon as you're done.</p>{/if}
        <label class="f"><span>Your master password</span><input type="password" bind:value={master} autocomplete="off" disabled={busy} /></label>
        <p class="mut">Your own items are exported. Shared items, attached files, Sends and the trash are not.</p>
      </form>
    {:else if !look}<p>Choose a Bitwarden export, or a CSV file from Chrome, Edge, Firefox, 1Password, LastPass, KeePass or Dashlane.</p><button class="btn primary go" disabled={busy} onclick={read}>{busy ? 'Reading…' : 'Choose a file'}</button>
    {:else if look.sealed}<form id="seal" onsubmit={unseal}><label class="f"><span>The file's password</span><input type="password" bind:value={sealed} autocomplete="off" disabled={busy} /></label></form>
    {:else}
      <p><b>{s(look.total, 'item')} from {look.source}.</b> {look.doubles ? `${look.doubles} ${look.doubles === 1 ? 'is' : 'are'} already in this vault. ` : ''}{look.unsure ? `${look.unsure} of those ${look.unsure === 1 ? 'asks' : 'ask'} for your master password again, so only the name, username and website were compared. ` : ''}{look.folders ? `${s(look.folders, 'folder')} will be added.` : ''}{look.left ? ` ${s(look.left, 'item')} can't come along, because ${look.left === 1 ? 'it was' : 'they were'} in the trash or of a kind this app can't add.` : ''}</p>
      {#if look.doubles}<label class="ck"><input type="checkbox" bind:checked={doubles} />Add the ones that are already there again</label>{/if}
    {/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}{#if done}<p role="status"><b>{done}</b></p>{/if}
  {/if}
  {#snippet footer()}
    {#if open.length && tab === 'export'}<button class="btn primary" form="out" disabled={busy}>{busy ? 'Exporting…' : 'Export'}</button>
    {:else if look?.sealed}<button class="btn" onclick={() => (look = null)}>Choose another file</button><button class="btn primary" form="seal" disabled={busy || !sealed}>{busy ? 'Opening…' : 'Open the file'}</button>
    {:else if look && tab === 'import'}<button class="btn" disabled={busy} onclick={() => { look = null; error = '' }}>Choose another file</button><button class="btn primary" disabled={busy || !add} onclick={bring}>{busy ? 'Importing…' : add ? `Import ${s(add, 'item')}` : 'Nothing new to import'}</button>
    {:else}<button class="btn" onclick={() => (store.dialog = null)}>Close</button>{/if}
  {/snippet}
</Modal>
<style>
  p { max-width: 65ch; } form { display: grid; gap: 14px; } .two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; } .ck { display: flex; gap: 9px; align-items: center; } .go { justify-self: start; }
  .tabs { display: flex; gap: 4px; padding: 3px; border: 1px solid var(--field-line); border-radius: 8px; justify-self: start; position: relative; } .tabs label { padding: 5px 12px; border-radius: 5px; font-weight: 600; color: var(--mut); } .tabs label:hover { background: var(--row-hover); color: var(--fg); } .tabs .on, .tabs .on:hover { background: var(--act); color: var(--act-fg); } .tabs label:focus-within { outline: 2px solid var(--focus); outline-offset: 1px; }
</style>
