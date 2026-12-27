<script lang="ts">
  let { value }: { value: string } = $props()
</script>
<span class="mono">{#each value as c}<span class:d={/\d/.test(c)} class:s={/[^\dA-Za-z\s]/.test(c)}>{c}</span>{/each}</span>
<style>.mono { overflow-wrap: anywhere; user-select: text; white-space: pre-wrap; } .d { color: var(--sky); } .s { color: var(--red); }</style>
