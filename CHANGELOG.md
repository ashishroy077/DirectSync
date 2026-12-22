# Changelog

## 0.7.0 — 2026-12-23
- Family phones: every phone gets its own profile, folder, settings and history — save the connected phone, rename profiles, and jump straight into a phone's photos from the Back up screen.
- Searchable library: find photos by date range, sort newest/oldest/largest/name, star favourites and filter to them, press `/` to search and `Esc` to close a preview.
- Updates: DirectSync checks GitHub for a newer release when it opens (toggleable) and offers the installer download; backups and settings are untouched by updating.
- Restore/export is deliberately still last, planned for 1.0.0.

## 0.6.0 — 2026-12-23
- First-run onboarding wizard: connect phone → choose folder → first backup (skippable, shown once).
- Automatic backup up front: back up when you plug in (USB), Wi-Fi receiver on launch for QR pairing, weekly health check — plain-English toggles on the Back up screen.
- Backup health card: last backup, failures with one-tap check & retry.
- Duplicates & storage forecast: duplicate copies skipped and space saved, plus how many more backups fit.
- Safe-to-delete report: after a verified health check, exact space you could free on your phone, copyable report — DirectSync never deletes automatically.
- Wi-Fi screen in plain English: scan the QR code, pick photos, done.

## 0.5.0 — 2026-12-23
- Full mockup UI (not just a recolour): clean navy sidebar, one job per screen.
- Backup screen rebuilt around your phone: device card with model name (e.g. iPhone 15 Pro), new-items count and size, friendly progress ("Copying 342 of 1,240 — about 4 minutes left"), "All backed up" state.
- Simple choices up front — Save to, Skip screenshots, Separate folder for this phone — as proper toggles; everything technical (format, date cutoff, Android folders, USB repair) under **More options**, activity/queue under **Details**.
- One huge **Back Up Now** button; Pause/Cancel and Resume states in plain English.
- Removed duplicate Settings/About buttons and the platform switcher from the header.

## 0.4.0 — 2026-12-22
- Complete navy/teal redesign (#0A2540 / #0D9488 / #5EEAD4 / #F3F7FA), light + dark.
- Real desktop shell: fixed window, no page scroll — sidebar and content panes scroll internally.
- Plain-English UI: "Back up your phone photos", one big **Back Up Now** button, technical controls tucked into **More options**.
- New flat phone-to-folder logo, generated at build time (`npm run icons`), readable at 16px.
- First-run 1-2-3 steps and backup-health strip (last backup, failures with one-tap view).
- Keyboard shortcuts: Ctrl+1…7 switch screens.
- Release workflow: pushing a `v*` tag builds the Windows NSIS installer and publishes a GitHub release.
