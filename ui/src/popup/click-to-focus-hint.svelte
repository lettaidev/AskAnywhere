<script lang="ts">
  import { t } from "../lib/i18n";
</script>

<!-- Shown when Windows refused to give the popup keyboard focus: one click fixes it. -->
<p class="hint" role="status">{t("focus.hint")}</p>

<style>
  .hint {
    margin: 0;
    padding: 4px 8px;
    font-size: 12px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--accent) 15%, transparent);
  }
</style>
