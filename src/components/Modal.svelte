<script lang="ts">
  import type { Snippet } from 'svelte'
  import { X } from '@lucide/svelte'
  let { title, onclose, children, footer, width = 520, bare = false, calm = false }: { title: string; onclose: () => void; children: Snippet; footer?: Snippet; width?: number; bare?: boolean; /** Nothing is ready to be pressed by a key that was meant for something else. */ calm?: boolean } = $props()
  let el: HTMLDialogElement
  $effect(() => { el.showModal(); if (calm) return el.querySelector<HTMLElement>('.in')?.focus(); (el.querySelector<HTMLElement>('.body input, .body select') ?? el.querySelector<HTMLElement>('footer .primary') ?? el.querySelector<HTMLElement>('footer .btn'))?.focus() })
</script>
<dialog bind:this={el} style:width="{width}px" aria-labelledby="dlg-title" oncancel={(e) => { e.preventDefault(); onclose() }} onmousedown={(e) => e.target === el && onclose()}>
  <div class="in" tabindex="-1">
    <header><h2 id="dlg-title">{title}</h2><button class="icon" aria-label="Close" onclick={onclose}><X size={18} /></button></header>
    <div class="body" class:bare>{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</dialog>
<style>
  dialog { margin: auto; padding: 0; border: 1px solid var(--line); border-radius: 10px; background: var(--bg); color: var(--fg); box-shadow: var(--shadow); max-width: calc(100vw - 32px); }
  dialog::backdrop { background: rgb(8 14 44 / .5); }
  .in { outline: none; display: flex; flex-direction: column; max-height: calc(100vh - 80px); }
  header { display: flex; align-items: flex-start; gap: 12px; padding: 18px 16px 10px 22px; }
  h2 { font-size: 19px; flex: 1; padding-top: 3px; overflow-wrap: anywhere; }
  .body { padding: 2px 22px 20px; overflow: auto; display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; }
  .body.bare { padding: 0; display: block; overflow: hidden; border-top: 1px solid var(--line); border-radius: 0 0 10px 10px; }
  footer { display: flex; justify-content: flex-end; gap: 8px; padding: 14px 22px; border-top: 1px solid var(--line); background: var(--bar); border-radius: 0 0 10px 10px; }
</style>
