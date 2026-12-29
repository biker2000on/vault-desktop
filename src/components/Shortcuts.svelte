<script lang="ts">
  import { store } from '../lib/store.svelte'
  const keys: { title: string; list: [string, string[][]][] }[] = [
    { title: 'Find', list: [['Search all vaults', [['Ctrl', 'K']]], ['Search in this place', [['Ctrl', 'F']]], ['Widen the search by one stop', [['Alt', '↑']]], ['Same search, all vaults', [['Ctrl', 'Shift', 'F']]]] },
    { title: 'Copy', list: [['Password', [['Ctrl', 'P'], ['Enter']]], ['Username', [['Ctrl', 'U']]], ['One-time code', [['Ctrl', 'Shift', 'C']]]] },
    { title: 'Items', list: [['New item', [['Ctrl', 'N']]], ['Open the website', [['Ctrl', 'O']]], ['Edit', [['Ctrl', 'E'], ['F2']]], ['Save while editing', [['Ctrl', 'S']]], ['Move or share', [['Ctrl', 'M']]], ['Move to trash', [['Del']]], ['Password and username generator', [['Ctrl', 'G']]]] },
    { title: 'Select', list: [['One item', [['Space'], ['Ctrl', 'Click']]], ['A range', [['Shift', 'Click']]], ['Everything shown', [['Ctrl', 'A']]], ['Clear the selection', [['Esc']]]] },
    { title: 'Folders and collections', list: [['Open or close', [['→'], ['←']]], ['Rename', [['F2']]], ['Delete', [['Del']]]] },
    { title: 'Anywhere', list: [...(store.real && store.prefs.quick ? [['Quick search over any app', [store.prefs.quick.split('+')]] as [string, string[][]]] : []), ['Undo', [['Ctrl', 'Z']]], ['Lock all vaults', [['Ctrl', 'L']]], ['Settings', [['Ctrl', ',']]], ['Show this list', [['?']]]] },
  ]
</script>
<div class="ks">{#each keys as g}<section><h3>{g.title}</h3><dl>{#each g.list as [l, ways]}<div><dt>{l}</dt><dd>{#each ways as w, n}{#if n}<span class="mut">or</span>{/if}<span class="kb">{#each w as k}<kbd>{k}</kbd>{/each}</span>{/each}</dd></div>{/each}</dl></section>{/each}</div>
<p class="mut">Press <kbd>?</kbd> anytime to open this list.</p>
<style>
  .ks { columns: 2; column-gap: 36px; } section { break-inside: avoid; padding-bottom: 18px; } h3 { font-size: 15px; padding-bottom: 4px; }
  dl { margin: 0; } dl div { display: flex; justify-content: space-between; align-items: center; gap: 12px; min-height: 32px; } dd { margin: 0; display: flex; align-items: center; gap: 7px; white-space: nowrap; } .kb { display: flex; gap: 3px; }
  kbd { font: 600 12px/1 ui-monospace, 'Cascadia Mono', Consolas, monospace; min-width: 22px; text-align: center; padding: 4px 6px; border: 1px solid var(--field-line); border-radius: 4px; background: var(--bar); color: var(--fg); }
  @media (max-width: 860px) { .ks { columns: 1; } }
</style>
