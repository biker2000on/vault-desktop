<script lang="ts">
  import { totp } from '../lib/totp'
  import { HELD, live } from '../lib/live'
  import type { Item } from '../lib/types'
  let { secret, item }: { secret: string; item: Item } = $props()
  let code = $state(''), left = $state(30), bad = $state(false)
  $effect(() => {
    const key = secret, from = item
    let slot = -1, dead = false
    const tick = async () => {
      if (key === HELD) { try { const c = await live.code(from); if (!dead) { code = c.code; left = c.left; bad = false } } catch { if (!dead) bad = true } return }
      left = 30 - (Math.floor(Date.now() / 1000) % 30)
      const n = Math.floor(Date.now() / 30000)
      if (n === slot) return
      slot = n
      try { const c = await totp(key); if (!dead) { code = c; bad = false } } catch { bad = true }
    }
    tick(); const t = setInterval(tick, 1000)
    return () => { dead = true; clearInterval(t) }
  })
</script>
{#if bad}<span class="err">This authenticator key is not valid. </span>
{:else}<span class="c">{code.length === 6 ? `${code.slice(0, 3)} ${code.slice(3)}` : code}</span><span class="mut t" class:soon={left <= 5}>{left} s</span>{/if}
<style>.c { font-size: 21px; font-weight: 650; font-variant-numeric: tabular-nums; letter-spacing: .02em; } .t { margin-left: 10px; font-variant-numeric: tabular-nums; font-size: 13px; } .soon { color: var(--danger); font-weight: 600; }</style>
