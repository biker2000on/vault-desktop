<script lang="ts">
  import { Plus, X, Eye, EyeOff, WandSparkles, Star, Lock, LockOpen } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { base32 } from '../lib/totp'
  import { HELD, live } from '../lib/live'
  import { EDIT_FIELDS, TYPE_LABEL, type CustomField, type ItemType } from '../lib/types'
  import { webUrl } from '../lib/web'
  import Generator from './Generator.svelte'
  const d = $derived(store.draft!)
  const it = $derived(d.item)
  let shown = $state<Record<string, boolean>>({}), peek = $state<Record<string, string>>({}), problem = $state(''), gen = $state(false), genUser = $state(false), tried = $state(false)
  const sorted = (kind: 'folder' | 'col', owner: string) => store.siblings(kind, owner).slice().sort((a, b) => a.path.localeCompare(b.path))
  const cols = $derived(it.org ? sorted('col', it.org) : [])
  const totpErr = $derived.by(() => { const v = it.data.totp?.trim(); if (!v || v === HELD || /^(otpauth|steam):\/\//i.test(v)) return ''; try { return base32(v).length ? '' : 'Enter the full key.' } catch { return 'Use only the letters A to Z and digits 2 to 7.' } })
  const nameErr = $derived(tried && !it.name.trim() ? 'Enter a name so you can find this later.' : '')
  function save(e: Event) {
    e.preventDefault(); tried = true
    problem = it.org && !it.cols.length ? 'Choose at least one collection.' : it.type === 'ssh' && ['public', 'fingerprint', 'private'].some((k) => !it.data[k]) ? 'An SSH key needs its public key, fingerprint and private key.' : ''
    if (!it.name.trim()) return document.getElementById('ed-name')?.focus()
    if (!totpErr && !problem) void store.saveDraft()
  }
  // Hidden values stay out of the window until the eye is pressed. Looking at one doesn't count as changing it.
  const show = (key: string, v: string | undefined) => (v === HELD ? peek[key] ?? '' : v ?? '')
  const held: Record<string, boolean> = {}
  async function eye(key: string, at: string, v: string | undefined) {
    if (!shown[key] && v === HELD && !(key in peek)) try { peek[key] = await live.reveal(it, at) } catch (e) { return store.say(String(e)) }
    shown[key] = !shown[key]
  }
  /** Emptying a hidden value nobody has looked at leaves it alone, so a slip of the keyboard can't erase it. */
  function input(key: string, was: string | undefined, v: string) {
    if (was === HELD) held[key] = true
    return held[key] && (key in peek ? v === peek[key] : !v) ? HELD : v
  }
  const ids = new WeakMap<CustomField, string>()
  let count = 0
  /** Fields can be removed, so each one's shown state follows the field and not its position. */
  const idOf = (f: CustomField) => ids.get(f) ?? (ids.set(f, 'x' + count++), ids.get(f)!)
  function vault(id: string) { it.acc = id; it.folder = null; it.org = null; it.cols = [] }
  const orgs = $derived(store.orgs.filter((o) => o.acc === it.acc))
  const focus = (el: HTMLInputElement) => { if (d.isNew) el.focus() }
</script>
<form onsubmit={save} novalidate>
  <header><h2>{d.isNew ? 'New item' : 'Edit item'}</h2><button type="button" class="icon" class:fav={it.fav} aria-pressed={it.fav} aria-label="Favorite" onclick={() => (it.fav = !it.fav)}><Star size={18} fill={it.fav ? 'currentColor' : 'none'} /></button></header>
  <div class="body">
    {#if d.isNew}<div class="two">
      <label class="f"><span>Type</span><select value={it.type} onchange={(e) => { it.type = e.currentTarget.value as ItemType; if (it.type === 'login' && !it.uris.length) it.uris = ['']; if (it.type !== 'login') it.uris = []; it.data = {} }}>{#each Object.entries(TYPE_LABEL) as [k, l]}<option value={k}>{l}</option>{/each}</select></label>
      <label class="f"><span>Vault</span><select value={it.acc} onchange={(e) => vault(e.currentTarget.value)}>{#each store.unlocked.filter((a) => store.canWrite(a.id)) as a}<option value={a.id}>{a.name}</option>{/each}</select></label></div>
      {#if orgs.length}<label class="f"><span>Belongs to</span><select value={it.org ?? ''} onchange={(e) => { it.org = e.currentTarget.value || null; it.cols = [] }}><option value="">Only me</option>{#each orgs as o}<option value={o.id}>{o.name}</option>{/each}</select></label>{/if}{/if}
    <label class="f"><span>Name</span><input id="ed-name" bind:value={it.name} use:focus aria-invalid={!!nameErr} />{#if nameErr}<small class="err" role="alert">{nameErr}</small>{/if}</label>
    {#each EDIT_FIELDS[it.type] as f (it.type + f.key)}
      <div class="f"><label class="lab" for="ed-{f.key}">{f.key === 'totp' ? 'Authenticator key' : f.label}</label>
        {#if f.key === 'private' || f.key === 'public'}<div class="line"><textarea id="ed-{f.key}" class:mono={f.mono} spellcheck="false" placeholder={it.data[f.key] === HELD ? 'Type to replace' : ''} value={show(f.key, it.data[f.key])} oninput={(e) => (it.data[f.key] = input(f.key, it.data[f.key], e.currentTarget.value))}></textarea>
          {#if it.data[f.key] === HELD && !(f.key in peek)}<button type="button" class="icon" aria-label="Show {f.label.toLowerCase()}" onclick={() => eye(f.key, f.key, HELD)}><Eye size={17} /></button>{/if}</div>
        {:else}<div class="line"><input id="ed-{f.key}" class:mono={f.mono} type={f.hidden && !shown[f.key] ? 'password' : 'text'} autocomplete="off" spellcheck="false" placeholder={it.data[f.key] === HELD && !(f.key in peek) ? 'Type to replace' : ''} value={show(f.key, it.data[f.key])} oninput={(e) => (it.data[f.key] = input(f.key, it.data[f.key], e.currentTarget.value))} />
          {#if f.hidden}<button type="button" class="icon" aria-label="{shown[f.key] ? 'Hide' : 'Show'} {f.label.toLowerCase()}" onclick={() => eye(f.key, f.key, it.data[f.key])}>{#if shown[f.key]}<EyeOff size={17} />{:else}<Eye size={17} />{/if}</button>{/if}
          {#if f.key === 'password'}<button type="button" class="btn" aria-expanded={gen} onclick={() => (gen = !gen)}><WandSparkles size={15} />Generate</button>{/if}
          {#if f.key === 'username'}<button type="button" class="icon" aria-expanded={genUser} aria-label="Generate username" title="Generate username" onclick={() => (genUser = !genUser)}><WandSparkles size={16} /></button>{/if}</div>{/if}
        {#if f.key === 'username' && genUser}<Generator kinds={['user']} site={it.uris.map(webUrl).filter((u) => !!u).map((u) => new URL(u!).hostname)[0] ?? ''} onuse={(v) => { it.data.username = v; genUser = false }} />{/if}
        {#if f.key === 'totp' && totpErr}<small class="err" role="alert">{totpErr}</small>{/if}
        {#if f.key === 'password' && gen}<Generator kinds={['password', 'phrase']} onuse={(v) => { it.data.password = v; shown.password = true; gen = false }} />{/if}</div>
    {/each}
    {#if it.type === 'login'}<div class="f"><span class="lab">Websites</span>{#each it.uris as _, n}<div class="line"><input aria-label="Website {n + 1}" bind:value={it.uris[n]} placeholder="https://" spellcheck="false" /><button type="button" class="icon" aria-label="Remove website" onclick={() => it.uris.splice(n, 1)}><X size={16} /></button></div>{/each}<button type="button" class="add" onclick={() => it.uris.push('')}><Plus size={15} />Add website</button></div>{/if}
    {#if !it.org || !d.isNew}<label class="f"><span>Folder</span><select value={it.folder ?? ''} onchange={(e) => (it.folder = e.currentTarget.value || null)}><option value="">No folder</option>{#each sorted('folder', it.acc) as p}<option value={p.id}>{p.path}</option>{/each}</select></label>{/if}
    {#if it.org}<fieldset><legend class="lab">Collections in {store.org(it.org).name}</legend><div class="cols">{#each cols as p}<label><input type="checkbox" disabled={p.readOnly} checked={it.cols.includes(p.id)} onchange={(e) => (it.cols = e.currentTarget.checked ? [...it.cols, p.id] : it.cols.filter((c) => c !== p.id))} />{p.path}</label>{/each}</div></fieldset>{/if}
    <label class="f"><span>Notes</span><textarea bind:value={it.notes}></textarea></label>
    <div class="f"><span class="lab">Extra fields</span>
      {#each it.fields as f, n (idOf(f))}{@const k = idOf(f)}<div class="line"><input aria-label="Field name" placeholder="Name" bind:value={f.name} />
        {#if f.kind === 2}<label class="yes"><input type="checkbox" checked={f.value === 'true'} onchange={(e) => (f.value = String(e.currentTarget.checked))} />Yes</label>
        {:else if f.kind === 3}<span class="mut yes">Linked</span>
        {:else}<input aria-label="Field value" placeholder={f.value === HELD && !(k in peek) ? 'Hidden' : 'Value'} type={f.hidden && !shown[k] ? 'password' : 'text'} autocomplete="off" value={show(k, f.value)} oninput={(e) => (f.value = input(k, f.value, e.currentTarget.value))} />
          {#if f.hidden}<button type="button" class="icon" aria-label="{shown[k] ? 'Hide' : 'Show'} {f.name || 'value'}" onclick={() => eye(k, 'field:' + f.from, f.value)}>{#if shown[k]}<EyeOff size={16} />{:else}<Eye size={16} />{/if}</button>{/if}
          <button type="button" class="icon" class:lk={f.hidden} title={f.hidden ? 'Kept hidden' : 'Always visible'} aria-pressed={f.hidden} aria-label="Keep this field hidden" onclick={() => { f.hidden = !f.hidden; f.kind = f.hidden ? 1 : 0 }}>{#if f.hidden}<Lock size={16} />{:else}<LockOpen size={16} />{/if}</button>{/if}
        <button type="button" class="icon" aria-label="Remove field" onclick={() => it.fields.splice(n, 1)}><X size={16} /></button></div>{/each}
      <button type="button" class="add" onclick={() => it.fields.push({ name: '', value: '', hidden: false, kind: 0 })}><Plus size={15} />Add field</button></div>
  </div>
  {#if problem || d.error}<p class="err bad" role="alert">{problem || `Not saved: ${d.error}`}</p>{/if}
  <footer><button type="button" class="btn" disabled={store.saving} onclick={() => store.guard(() => {})}>Cancel</button><button class="btn primary" disabled={store.saving}>{store.saving ? 'Saving…' : 'Save'}</button></footer>
</form>
<style>
  form { display: flex; flex-direction: column; height: 100%; } header { display: flex; justify-content: space-between; align-items: center; padding: 20px 16px 12px 22px; } h2 { font-size: 21px; } .fav { color: var(--orange); }
  .body { flex: 1; overflow: auto; padding: 4px 22px 24px; display: grid; gap: 16px; align-content: start; } .f { display: grid; gap: 5px; } .two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; } .line { display: flex; gap: 6px; align-items: center; } .line input { min-width: 0; } input, textarea { user-select: text; }
  .add { display: flex; align-items: center; gap: 6px; font-weight: 600; justify-self: start; padding: 4px 0; } .add:hover { text-decoration: underline; text-underline-offset: 3px; }
  fieldset { border: 0; padding: 0; min-width: 0; } .cols { margin-top: 5px; max-height: 170px; overflow: auto; border: 1px solid var(--field-line); border-radius: 6px; padding: 8px 10px; display: grid; gap: 7px; } .cols label { display: flex; gap: 8px; align-items: center; }
  .yes { flex: 1; display: flex; align-items: center; gap: 7px; min-width: 0; } .lk { color: var(--act); } .bad { padding: 10px 22px; }
  footer { display: flex; justify-content: flex-end; gap: 8px; padding: 12px 22px; border-top: 1px solid var(--line); background: var(--bar); }
</style>
