<script lang="ts">
  import Icon, { isIconName } from "./icon.svelte";

  // A command's mark: the emoji the user set, else the built-in's icon (custom commands
  // without an emoji show nothing).
  let { emoji, icon = "", size = 14 }: { emoji: string; icon?: string; size?: number } = $props();
</script>

{#if emoji}
  <span class="emoji" aria-hidden="true">{emoji}</span>
{:else if isIconName(icon)}
  <Icon name={icon} {size} />
{/if}
