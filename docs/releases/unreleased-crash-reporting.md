# Unreleased — crash / bug reporting (client)

- Local app logs under `$XDG_DATA_HOME/protonbuddy/logs/app.log` and panic
  dumps under `crashes/` (no network in the panic hook).
- Separate **Allow crash and bug reports** setting and post-crash consent dialog;
  Settings → **Report a problem**.
- Silent v2 contributor enrollment + `0600` token store for all consented uploads.
- Authenticated ingest via Bearer; new builds no longer write anonymous
  `/v1/submissions`. See `docs/privacy-crash-reporting.md`.
