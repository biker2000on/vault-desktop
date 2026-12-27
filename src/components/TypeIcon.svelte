<script lang="ts">
  import { KeyRound, CreditCard, StickyNote, IdCard, SquareTerminal } from '@lucide/svelte'
  import type { ItemType } from '../lib/types'
  let { type, size = 17 }: { type: ItemType; size?: number } = $props()
  const icons = { login: KeyRound, card: CreditCard, note: StickyNote, identity: IdCard, ssh: SquareTerminal }
  const I = $derived(icons[type])
</script>
<I {size} strokeWidth={1.9} aria-hidden="true" />
