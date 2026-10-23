<script lang="ts">
  import { t } from "../lib/i18n";
</script>

<!-- Shown when Windows refused to give the popup keyboard focus: one click fixes it. -->
<p class="hint" role="status">{t("focus.hint")}</p>

<style>
  .hint {
    margin: 0;
    padding: 6px 16px;
    font-size: 12px;
    color: var(--accent-text);
    background: var(--accent-soft);
    border-bottom: 1px solid var(--accent-line);
  }
</style>
