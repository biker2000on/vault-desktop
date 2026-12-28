<script lang="ts">
  import { store } from '../lib/store.svelte'
  let asking = $state(false), error = $state('')
  async function set(keys: string | null) { asking = false; error = (await store.setQuick(keys)) ?? '' }
  function key(e: KeyboardEvent) {
    if (!asking || e.key === 'Tab') return
    e.preventDefault(); e.stopPropagation()
    if (e.key === 'Escape') { asking = false; return }
    if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return
    if (!e.ctrlKey && !e.altKey) { error = 'Include Ctrl or Alt, so it doesn\'t get in the way of typing.'; return }
    void set([e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.code.replace(/^(Key|Digit)/, '')].filter(Boolean).join('+'))
  }
</script>
<div class="set"><span>Quick search over any app</span><span class="r">
  <button class="btn" aria-label="Change the quick search shortcut" onkeydown={key} onclick={() => { asking = true; error = '' }} onblur={() => (asking = false)}>{asking ? 'Press the keys…' : store.prefs.quick ?? 'Off'}</button>
  {#if store.prefs.quick}<button class="btn" aria-label="Turn quick search off" onclick={() => set(null)}>Turn off</button>{/if}</span></div>
{#if error}<p class="err" role="alert">{error}</p>{/if}
<style>.set { display: flex; justify-content: space-between; align-items: center; min-height: 36px; gap: 16px; } .r { display: flex; gap: 6px; }</style>
