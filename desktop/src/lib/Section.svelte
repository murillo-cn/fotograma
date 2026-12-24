<script>
  let { title, open = true, changed = false, onreset, children } = $props();
  let isOpen = $state(open);
</script>
<section>
  <header>
    <button class="head" aria-expanded={isOpen} onclick={() => (isOpen = !isOpen)}>
      <svg viewBox="0 0 10 10" class:down={isOpen}><path d="M3 1.5 7 5 3 8.5" /></svg>{title}
    </button>
    {#if changed && onreset}<button class="text" onclick={onreset}>Zerar</button>{/if}
  </header>
  {#if isOpen}<div class="body">{@render children()}</div>{/if}
</section>
<style>
  section { border-bottom: 1px solid var(--line); }
  header { display: flex; align-items: center; padding-right: 14px; }
  .head { flex: 1; display: flex; gap: 8px; align-items: center; height: 36px; padding: 0 14px; text-align: left; font-weight: 600; color: var(--text); }
  svg { width: 9px; fill: none; stroke: var(--dim); stroke-width: 1.4; transition: transform .12s; }
  .down { transform: rotate(90deg); }
  .body { padding: 2px 14px 14px; display: grid; gap: 7px; }
</style>
