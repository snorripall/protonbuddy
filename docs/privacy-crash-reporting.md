# Crash reporting and install authentication

ProtonBuddy keeps diagnostics **local-first**. File logs and panic dumps are
written under `$XDG_DATA_HOME/protonbuddy/` without contacting the network:

| Path | Purpose |
|---|---|
| `logs/app.log` | Rolling app log (stderr is also used) |
| `crashes/crash-<unix>.txt` | Panic message + backtrace (no HTTP in the hook) |
| `contributor.json` | Silent v2 install credential (`0600`) |

## Consents (separate)

- **Share anonymized telemetry** — launch-option / recommendation donation.
- **Allow crash and bug reports** — crash dumps and “Report a problem”.

The post-crash “Send crash report?” dialog appears at most **once per dump**.
Dismissing (**Not now** / **No thanks**) or sending (**Send report**) stores that
dump’s identity (`name:mtime:len`) in `handled_crash_dumps` inside settings so
the same file will not prompt again. A later panic creates a new dump and can
prompt again. A global opt-out (`crash_report_consent: false`) suppresses the
dialog entirely.

Enabling either consent does **not** create an account. When a consented upload
first needs a token, the app silently enrolls this install via
`POST /v2/contributors` (`ingest-v1`) and stores the Bearer upload token locally.

## What a crash/bug report may include

With crash-report consent:

- App version, client name/channel
- OS/arch, distro, kernel, GameMode/MangoHUD booleans
- CPU brand, RAM (decimal string), GPU PCI id + driver versions
- Redacted panic text, stack fingerprint, truncated redacted log tail
- Optional short user note (when provided)

## What is never uploaded

Steam account IDs, `localconfig.vdf`, cover cache, raw `install_salt`, absolute
home/Steam userdata paths, env dumps, passwords, or email addresses (stripped
from logs when present).

## Authenticated ingest

New builds do **not** perform unauthenticated `/v1/submissions` writes. Consented
writes use the shared install Bearer token against the v2 API base
(`api_endpoint`, default `https://api.protonbuddy.app`). Public recommendation
reads may still use a legacy `/v1` GET where the API allows it.
