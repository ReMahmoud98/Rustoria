# Retired external mod system

The former `rustoria-mod-api`, `rustoria-mod-manifest`, and `rustoria-mod-loader` crates are excluded from the active Cargo workspace by the built-in-only product decision dated 2026-12-07.

They are retained temporarily as historical source only. They are not compiled as part of Rustoria, are not loaded by the game, and must not be reintroduced into runtime startup. Remove these directories only after checking all legacy save migration and documentation references; do not discard any save compatibility code as part of that cleanup.
