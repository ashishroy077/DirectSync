# Changelog

## 0.4.0 — 2026-12-22
- Complete navy/teal redesign (#0A2540 / #0D9488 / #5EEAD4 / #F3F7FA), light + dark.
- Real desktop shell: fixed window, no page scroll — sidebar and content panes scroll internally.
- Plain-English UI: "Back up your phone photos", one big **Back Up Now** button, technical controls tucked into **More options**.
- New flat phone-to-folder logo, generated at build time (`npm run icons`), readable at 16px.
- First-run 1-2-3 steps and backup-health strip (last backup, failures with one-tap view).
- Keyboard shortcuts: Ctrl+1…7 switch screens.
- Release workflow: pushing a `v*` tag builds the Windows NSIS installer and publishes a GitHub release.
