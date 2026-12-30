<script lang="ts">
  import { KeyRound, Plus } from '@lucide/svelte'
  import { store } from '../lib/store.svelte'
  import { live, type PasskeyPrompt } from '../lib/live'
  import type { Item } from '../lib/types'
  import Modal from './Modal.svelte'
  import Unlock from './Unlock.svelte'
  let { p }: { p: PasskeyPrompt } = $props()
  let chosen = $state(''), item = $state(''), q = $state(''), sent = $state(false)
  const accounts = $derived(store.accounts.filter((a) => p.accounts.includes(a.id) && (p.stage === 'unlock' || !a.locked)))
  /** claude.ai for https://www.claude.ai/login, so a login for any part of the site is offered. */
  const host = (u: string) => { try { return new URL(u.includes('://') ? u : 'https://' + u).hostname.toLowerCase() } catch { return '' } }
  const fits = (i: Item) => i.uris.some((u) => { const h = host(u); return !!h && (h === p.rp || h.endsWith('.' + p.rp) || (p.rp.endsWith('.' + h) && h.includes('.'))) })
  const same = (i: Item) => (i.data.username ?? '').toLowerCase() === p.user.toLowerCase()
  const free = (i: Item) => i.type === 'login' && !i.passkeys && store.canChange(i) && !i.reprompt && !i.fixed
  /** Starts on the vault that already has a login for this website. */
  const likely = $derived.by(() => { const l = p.stage === 'save' ? store.live.filter((i) => free(i) && fits(i)) : []; return (l.find(same) ?? l[0])?.acc })
  const acc = $derived(accounts.find((a) => a.id === chosen) ?? accounts.find((a) => a.id === likely) ?? accounts[0])
  const logins = $derived.by(() => {
    if (p.stage !== 'save' || !acc) return []
    const t = q.trim().toLowerCase(), can = store.live.filter((i) => i.acc === acc.id && free(i))
    return can.filter((i) => (t ? `${i.name} ${i.data.username ?? ''}`.toLowerCase().includes(t) : fits(i))).sort((a, b) => +same(b) - +same(a) || a.name.localeCompare(b.name)).slice(0, 50)
  })
  const pick = $derived(logins.some((i) => i.id === item) || item === 'new' ? item : logins.find((i) => fits(i) && same(i))?.id ?? (q ? logins[0]?.id : '') ?? 'new')
  const raw = (id: string) => id.slice(id.indexOf(':') + 1)
  const cancel = () => void live.passkeyAnswer(p.id, null)
  function use(a: { acc: string; item: string | null }) { sent = true; void live.passkeyAnswer(p.id, a) }
</script>
{#if p.stage === 'unlock' && acc}
  <Modal firm title="{p.rp} is asking for a passkey" onclose={cancel} width={440}>
    {#if accounts.length > 1}<label class="f"><span>Vault to unlock</span><select value={acc.id} onchange={(e) => (chosen = e.currentTarget.value)}>{#each accounts as a (a.id)}<option value={a.id}>{a.name} ({a.email})</option>{/each}</select></label>{/if}
    {#key acc.id}<Unlock account={acc} bare />{/key}
  </Modal>
{:else if p.stage === 'pick'}
  <Modal firm title="Sign in to {p.rp}" onclose={cancel} width={440}>
    <p>Choose the passkey to use.</p>
    <ul>{#each p.options as o}{@const a = store.acc(o.acc)}{@const i = store.itemById.get(`${o.acc}:${o.item}`)}<li><button class="row" disabled={sent} onclick={() => use({ acc: o.acc, item: o.item })}><KeyRound size={18} /><span class="tx"><b class="cut">{i?.name || o.user || 'Untitled'}</b><span class="mut cut">{[o.user || 'No username', a?.name].filter(Boolean).join(', ')}</span></span></button></li>{/each}</ul>
    {#snippet footer()}<button class="btn" onclick={cancel}>Cancel</button>{/snippet}
  </Modal>
{:else if p.stage === 'save' && acc}
  <Modal firm title="Save a passkey for {p.rp}" onclose={cancel} width={480}>
    <p>{#if p.user}For <b>{p.user}</b>.{' '}{/if}Choose the login to keep it in.</p>
    {#if accounts.length > 1}<label class="f"><span>Vault</span><select value={acc.id} onchange={(e) => { chosen = e.currentTarget.value; item = '' }}>{#each accounts as a (a.id)}<option value={a.id}>{a.name}</option>{/each}</select></label>{/if}
    <input placeholder="Find another login" aria-label="Find another login" bind:value={q} oninput={() => (item = '')} />
    <div class="list">
      {#each logins as i (i.id)}<label class:on={pick === i.id}><input type="radio" name="login" checked={pick === i.id} onchange={() => (item = i.id)} /><span class="tx"><span class="cut">{i.name}</span><span class="mut cut">{i.data.username || 'No username'}{i.org ? `, shared with ${store.org(i.org).name}` : ''}</span></span></label>{/each}
      <label class:on={pick === 'new'}><input type="radio" name="login" checked={pick === 'new'} onchange={() => (item = 'new')} /><Plus size={16} /><span>New login</span></label>
    </div>
    <p class="mut">Logins that already have a passkey aren't listed.</p>
    {#snippet footer()}<button class="btn" onclick={cancel}>Cancel</button><button class="btn primary" disabled={sent} onclick={() => use({ acc: acc.id, item: pick === 'new' ? null : raw(pick) })}>Save passkey</button>{/snippet}
  </Modal>
{/if}
<style>
  p { max-width: 65ch; } ul { list-style: none; padding: 0; display: grid; gap: 6px; }
  .row { display: flex; align-items: center; gap: 12px; width: 100%; padding: 10px 12px; text-align: left; border: 1px solid var(--field-line); border-radius: 6px; } .row:hover { background: var(--row-hover); } .row:disabled { opacity: .5; }
  .tx { display: grid; min-width: 0; flex: 1; }
  .list { max-height: 260px; overflow: auto; border: 1px solid var(--field-line); border-radius: 6px; padding: 4px; } .list label { display: flex; align-items: center; gap: 10px; padding: 7px 10px; border-radius: 5px; } .list label:hover { background: var(--row-hover); } .list label.on { background: var(--row); } input[type=radio] { width: 15px; height: 15px; accent-color: var(--act); flex: none; }
</style>
