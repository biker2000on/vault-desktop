<script lang="ts">
  import { store } from '../lib/store.svelte'
  const m = $derived(store.menu!)
  let el: HTMLElement
  const back = document.activeElement as HTMLElement | null
  let pos = $state({ x: 0, y: 0 })
  $effect(() => { const b = el.getBoundingClientRect(); pos = { x: Math.max(8, Math.min(m.x, innerWidth - b.width - 8)), y: Math.max(8, Math.min(m.y, innerHeight - b.height - 8)) }; el.querySelector<HTMLElement>('button:not(:disabled)')?.focus() })
  const close = () => { store.menu = null; back?.focus?.() }
  function key(e: KeyboardEvent) {
    e.stopPropagation()
    const all = [...el.querySelectorAll<HTMLElement>('button:not(:disabled)')], n = all.indexOf(document.activeElement as HTMLElement)
    if (e.key === 'ArrowDown') { e.preventDefault(); all[(n + 1) % all.length]?.focus() }
    else if (e.key === 'ArrowUp') { e.preventDefault(); all[(n - 1 + all.length) % all.length]?.focus() }
    else if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); close() }
  }
</script>
<div class="veil" role="presentation" onmousedown={close} oncontextmenu={(e) => { e.preventDefault(); close() }}></div>
<div class="menu" role="menu" tabindex="-1" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px" onkeydown={key}>
  {#each m.entries as x}{#if x.sep}<hr />{/if}<button role="menuitem" class:danger={x.danger} disabled={x.disabled} onclick={() => { store.menu = null; x.run?.() }}><span>{x.label}</span>{#if x.keys}<span class="key">{x.keys}</span>{/if}</button>{/each}
</div>
<style>
  .veil { position: fixed; inset: 0; z-index: 40; } .menu { position: fixed; z-index: 41; min-width: 220px; padding: 5px; background: var(--bg); color: var(--fg); border: 1px solid var(--field-line); border-radius: 8px; box-shadow: var(--shadow); }
  button { display: flex; justify-content: space-between; gap: 24px; width: 100%; padding: 7px 10px; border-radius: 5px; text-align: left; } button:hover, button:focus-visible { background: var(--row); outline: 0; } button:disabled { opacity: .45; background: none; } .danger { color: var(--danger); } hr { border: 0; border-top: 1px solid var(--line); margin: 5px 0; }
</style>
