<script lang="ts">
  import { mark } from '../lib/search'
  let { text, terms }: { text: string; terms: string[] } = $props()
</script>
{#each mark(text, terms) as p}{#if p.hit}<mark>{p.t}</mark>{:else}{p.t}{/if}{/each}
