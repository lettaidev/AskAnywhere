# Phase 3: UI, i18n, docs

## Files

- Delete `ui/src/lib/provider-presets.ts` + `.test.ts`; `isLocalUrl` moves to new
  `ui/src/lib/provider-url.ts` (+ `provider-url.test.ts`), used for the key label only.
- `ui/src/lib/settings-client.ts`: `baseUrl` → `endpointUrl`; `ApiFormat | null` not in IPC
  type (form-local); `providerTest` → `invoke<void>`; drop `TestView`.
- `ui/src/lib/provider-form.svelte`: remove preset select, `applyPreset`, endpoint preview,
  server-model datalist; `apiFormat` starts `null` for new provider, radios `required`; Test
  refuses with "pick a format" text when null; field "Endpoint URL" + generic hint (full URL,
  path included, used as typed); test result "Connected".
- `ui/src/onboarding/provider-step.svelte`: remove Gemini link (+ `openLink` import if unused);
  check `capabilities/onboarding.json` `open_link` still needed by other steps.
- `ui/src/settings/providers-section.svelte`: `provider.endpointUrl`.
- `ui/src/lib/i18n/en.json`, `vi.json`: remove `form.preset`, `form.presetCustom`,
  `form.endpoint`, `form.testOkNoList`, `form.testModelMissing`, `onboarding.noKey`,
  `onboarding.geminiKey`; `form.baseUrl` → `form.endpointUrl` + `form.endpointUrlHint`;
  `form.formatMissing`; `form.testOk` (no count); `settings.providersHint` and
  `error.endpointNotFound` without provider names / "base URL".
- Docs: `README.md` (EN + VI user guide: no provider list, no Gemini link; live test env),
  `docs/system-architecture.md` (provider schema, form, onboarding), `docs/privacy-statement.md`
  if it mentions base URL, `docs/development-roadmap.md` entry.

## Validation

`pnpm -C ui check`, `pnpm -C ui test` (i18n key parity), manual: add provider, Test, Save,
popup request; restart with a v1 settings file → old providers gone.

## Risks

- Removing i18n keys still referenced → `pnpm check` / i18n test catch it.
