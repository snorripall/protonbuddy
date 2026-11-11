# Benchmark schema fixtures

Sanitized, deterministic examples of the emitted schema, not live game captures.
Verified against MangoHUD 0.8.2 commit
`a37b007e8018738270c9282c3a53b0ed7e786bcf`, `src/logging.cpp`:
https://github.com/flightlessmango/MangoHud/blob/a37b007e8018738270c9282c3a53b0ed7e786bcf/src/logging.cpp

`writeFileHeaders` defines system metadata, optional v1/version/section banners
and named metric columns. `writeToFile` writes elapsed nanoseconds.
`try_log` records the measured FPS and frametime; `logging` uses a distinct
nonzero interval. Frametime is milliseconds, not inferred from magnitude.
`writeSummary` emits a separate aggregate schema with upstream low definitions.

`per-frame.csv` uses the complete pinned column order and optional banners.
`interval.csv` exercises reordered and extra columns without version banners.
Their sampling provenance is supplied separately by tests or the capture caller;
the CSV alone does not prove per-frame collection. `summary.csv` uses the
complete upstream aggregate header and is never returned as frame samples.
`unknown.csv` is the legacy synthetic format and must be refused.
