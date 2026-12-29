<script lang="ts">
  import type { Snippet } from 'svelte'
  // takes what Modal takes, so one view can be either
  let { title, children, footer }: { title: string; onclose?: () => void; children: Snippet; footer?: Snippet; width?: number } = $props()
</script>
<section class="pane" aria-label={title}>
  <h2>{title}</h2>
  {@render children()}
  {#if footer}<div class="foot">{@render footer()}</div>{/if}
</section>
<style>
  .pane { display: grid; gap: 14px; align-content: start; max-width: 720px; }
  h2 { font-size: 19px; padding-bottom: 2px; }
  .foot { display: flex; gap: 8px; padding-top: 4px; }
</style>
