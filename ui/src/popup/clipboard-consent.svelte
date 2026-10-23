<script lang="ts">
  import { t } from "../lib/i18n";

  // Asked once before the first Ctrl+C capture while Windows clipboard history or cloud sync
  // is on: nothing was copied yet. Either answer closes the popup; after "allow" the user
  // presses the hotkey again.

  let { onanswer }: { onanswer: (uiaOnly: boolean) => void } = $props();
</script>

<section class="consent" role="alert">
  <p>{t("consent.text")}</p>
  <div class="buttons">
    <button type="button" class="primary" onclick={() => onanswer(false)}>
      {t("consent.allow")}
    </button>
    <button type="button" onclick={() => onanswer(true)}>{t("consent.uiaOnly")}</button>
  </div>
  <p class="hint">{t("consent.uiaOnlyHint")}</p>
</section>

<style>
  .consent {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  p {
    margin: 0;
    font-size: 13px;
  }

  .hint {
    font-size: 12px;
    opacity: 0.75;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  button {
    padding: 4px 10px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  button.primary {
    color: #ffffff;
    background: var(--accent);
    border-color: var(--accent);
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
</style>
