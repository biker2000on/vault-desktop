<script lang="ts">
  import { live } from '../lib/live'
  let on = $state<boolean | null>(null), error = $state('')
  $effect(() => { live.startsWithWindows().then((x) => (on = x), (e) => (error = String(e))) })
  async function set(to: boolean) { error = ''; try { on = await live.startWithWindows(to) } catch (e) { on = !to; error = String(e) } }
</script>
<label class="set"><span>Start with Windows, in the tray</span><input type="checkbox" checked={!!on} disabled={on === null} onchange={(e) => set(e.currentTarget.checked)} /></label>
{#if error}<p class="err" role="alert">{error}</p>{/if}
<style>.set { display: flex; justify-content: space-between; align-items: center; min-height: 36px; gap: 16px; }</style>
