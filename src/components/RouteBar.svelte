<script lang="ts">
  import { Lock } from '@lucide/svelte'
  import { store, scopeKey, s } from '../lib/store.svelte'
  let ol: HTMLElement
  let was: number | null = null
  // The "you are here" stop rides along the line when the place changes.
  $effect(() => {
    void store.stops
    const el = ol.querySelector<HTMLElement>('li.last i')
    if (!el) return
    const x = el.parentElement!.parentElement!.offsetLeft
    if (was !== null && was !== x && !matchMedia('(prefers-reduced-motion: reduce)').matches) el.animate([{ transform: `translateX(${was - x}px)` }, { transform: 'none' }], { duration: 240, easing: 'cubic-bezier(.16, 1, .3, 1)' })
    was = x
  })
</script>
<ol aria-label="Where you are" class:all={store.scope.kind === 'all'} bind:this={ol}>
  {#each store.stops as st, n (scopeKey(st.scope))}
    {@const last = n === store.stops.length - 1}
    {@const a = store.scopeAcc(st.scope)}
    {@const c = store.searching ? store.countIn(st.scope) : null}
    <li class:last class:first={n === 0} class:trunk={store.scope.kind === 'all'} data-line={a?.line}>
      <button onclick={() => !last && store.go(st.scope, true)} aria-current={last ? 'location' : undefined} title={last ? st.label : store.searching ? `Search ${st.label} instead` : `Go to ${st.label}`}>
        <i></i><span class="cut l">{st.label}</span>
        {#if c !== null}<span class="n" class:zero={!c} aria-label={s(c, 'match', 'matches')}>{c}</span>{/if}
      </button>
    </li>
  {/each}
  {#if store.scope.kind === 'all'}{#each store.accounts as a, n (a.id)}
    {@const c = store.searching && !a.locked ? store.countIn({ kind: 'vault', acc: a.id }) : null}
    <li class="vault" class:end={n === store.accounts.length - 1} data-line={a.line}>
      <svg width="28" height="42" fill="none" stroke="var(--l)" stroke-width="4" aria-hidden="true"><path d="M0 9Q12 9 12 21V25" /><circle cx="12" cy="31" r="6" fill="var(--bg)" /></svg>
      <button onclick={() => store.go({ kind: 'vault', acc: a.id }, true)} title={a.locked ? `Unlock ${a.name}` : store.searching ? `Search ${a.name} only` : `Go to ${a.name}`}>
        <span class="cut l">{a.name}</span>{#if a.locked}<Lock size={13} aria-label="Locked" />{:else if c !== null}<span class="n" class:zero={!c} aria-label={s(c, 'match', 'matches')}>{c}</span>{/if}
      </button>
    </li>
  {/each}{/if}
</ol>
<style>
  ol { position: relative; display: flex; padding: 0; list-style: none; height: 44px; }
  li { position: relative; flex: 0 1 132px; min-width: 0; }
  li.last { flex: 1 0 auto; max-width: 240px; } li.last.trunk { flex: 0 0 132px; }
  li:not(.last, .vault)::before, .trunk::before, .vault:not(.end)::before { content: ''; position: absolute; top: 7px; left: 8px; right: -8px; height: 4px; background: var(--l, var(--field-line)); }
  .trunk::before { right: 0; } .vault:not(.end)::before { left: 0; right: 0; background: var(--field-line); }
  li.first { --l: var(--field-line); }
  .vault { flex: 0 1 180px; } .vault svg { position: absolute; left: 0; top: 0; } .vault button { padding-left: 25px; align-items: center; }
  button { position: relative; display: grid; grid-template-columns: minmax(0, auto) auto; justify-content: start; align-items: baseline; column-gap: 6px; text-align: left; max-width: 100%; padding: 22px 10px 2px 0; color: var(--mut); border-radius: 4px; }
  i { position: absolute; top: 0; left: 0; width: 18px; height: 18px; border-radius: 50%; border: 4px solid var(--l, var(--field-line)); background: var(--bg); }
  li:not(.last) button:hover { color: var(--fg); } li:not(.last) button:hover .l { text-decoration: underline; text-underline-offset: 3px; }
  .last button { color: var(--fg); font-weight: 700; } .last i { background: var(--here); z-index: 1; }
  .n { font-weight: 700; font-size: 13px; color: var(--fg); background: var(--line); border-radius: 4px; padding: 0 5px; font-variant-numeric: tabular-nums; }
  .last .n { background: var(--here); color: var(--here-fg); }
  @container (max-width: 560px) {
    .all { height: auto; flex-wrap: wrap; row-gap: 8px; column-gap: 14px; } .all .trunk { flex: 0 0 100%; max-width: none; } .all .trunk::before, .all .vault::before, .all path { display: none; }
    .all .vault { flex: 0 0 auto; max-width: 100%; } .all svg { top: -19px; left: -5px; } .all .vault button { padding: 2px 0 2px 20px; }
  }
  .n.zero { background: none; color: var(--mut); font-weight: 400; }
</style>
