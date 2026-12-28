<script lang="ts">
  import { store } from '../lib/store.svelte'
  import { live, type AliasService } from '../lib/live'
  import type { Item } from '../lib/types'
  let { site, onmade }: { site: string; onmade: (v: string) => void } = $props()
  /** `find` is what an item with its key is probably called. */
  const ALL: { id: AliasService; name: string; find: RegExp; domain?: string; server?: string }[] = [
    { id: 'addy', name: 'addy.io', find: /addy/i, domain: 'anonaddy.me', server: 'https://app.addy.io' }, { id: 'simplelogin', name: 'SimpleLogin', find: /simple ?login/i, server: 'https://app.simplelogin.io' },
    { id: 'duck', name: 'DuckDuckGo', find: /duck/i }, { id: 'fastmail', name: 'Fastmail', find: /fastmail/i }, { id: 'relay', name: 'Firefox Relay', find: /relay/i }, { id: 'forwardemail', name: 'Forward Email', find: /forward ?email/i, domain: 'example.com' },
  ]
  const KEY = 'vault-desktop-alias'
  const was = (() => { try { return JSON.parse(localStorage.getItem(KEY) ?? '{}') } catch { return {} } })()
  // Which item holds the key is remembered, never the key.
  let service = $state<AliasService>(was.service ?? 'addy'), mine = $state<Record<string, { item?: string; domain?: string; server?: string }>>(was.mine ?? {}), pasted = $state(''), into = $state(''), busy = $state(false), error = $state('')
  const sv = $derived(ALL.find((x) => x.id === service)!), own = $derived(mine[service] ?? {})
  const keys = $derived(store.live.filter((i) => ['login', 'note'].includes(i.type) && !i.reprompt && (i.id === own.item || sv.find.test(i.name))))
  const chosen = $derived(keys.find((i) => i.id === own.item) ?? null)
  const homes = $derived(store.unlocked.filter((a) => store.canWrite(a.id)))
  const set = (x: object) => { mine[service] = { ...own, ...x }; localStorage.setItem(KEY, JSON.stringify({ service, mine: $state.snapshot(mine) })) }
  async function make() {
    if (busy) return
    busy = true; error = ''
    try {
      let k: Item | null = chosen
      if (!k) {
        if (!pasted.trim()) throw 'Paste the API key from your account at the service.'
        const r = await store.keepKey(homes.find((a) => a.id === into)?.id ?? homes[0]?.id, `${sv.name} API key`, pasted.trim())
        if (typeof r === 'string') throw r
        k = r; pasted = ''; set({ item: k.id })
      }
      onmade(await live.aliasMake({ service, acc: k.acc, item: k.id.slice(k.acc.length + 1), server: own.server ?? '', domain: own.domain ?? '', site }))
      set({})
    } catch (e) { error = String(e) }
    busy = false
  }
</script>
<label class="f"><span>Service</span><select bind:value={service} onchange={() => (error = '')}>{#each ALL as x}<option value={x.id}>{x.name}</option>{/each}</select></label>
<label class="f"><span>API key</span><select value={chosen?.id ?? ''} onchange={(e) => set({ item: e.currentTarget.value })}><option value="">Paste a new one</option>{#each keys as k}<option value={k.id}>{k.name}, {store.acc(k.acc).name}</option>{/each}</select></label>
{#if !chosen}<label class="f"><span>Key from your account at {sv.name}</span><input type="password" bind:value={pasted} autocomplete="off" /></label>
  {#if homes.length > 1}<label class="f"><span>Keep it in</span><select bind:value={into}>{#each homes as a, n}<option value={n ? a.id : ''}>{a.name}</option>{/each}</select></label>{/if}
  <p class="mut">The key is saved as an item in your vault.</p>{/if}
{#if sv.domain}<label class="f"><span>Alias domain</span><input value={own.domain ?? ''} oninput={(e) => set({ domain: e.currentTarget.value })} placeholder={sv.domain} spellcheck="false" /></label>{/if}
{#if sv.server}<label class="f"><span>Server, if you run your own</span><input value={own.server ?? ''} oninput={(e) => set({ server: e.currentTarget.value })} placeholder={sv.server} spellcheck="false" /></label>{/if}
<button type="button" class="btn go" disabled={busy} onclick={make}>{busy ? 'Making an alias…' : 'Make an alias'}</button>
{#if error}<p class="err" role="alert">{error}</p>{/if}
<style>p { max-width: 65ch; font-size: 13px; } .go { justify-self: start; }</style>
