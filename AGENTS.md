# mcp-airbnb Development Guide

## Architecture
Single Rust crate, 2 binaries over 1 hexagonal backend (`mcp/` & `cli/` → `application/` → `adapters/` → `ports/` → `domain/`):
- `mcp-airbnb` (stdio MCP): **21 tools** (9 data, 12 analytical) & **21 resource templates** (RFC 6570). `airbnb` (CLI): same 21 tools (`--json`).
- Public data only (no login): Airbnb internal **GraphQL API** (persisted queries) primary, **HTML scraping** fallback.
- `src/domain/`: pure types, `analytics::compute_*`, `limits.rs`, no I/O. Wire `price_per_night == 0.0` = unknown (`Listing::known_price()`, `ListingDetail::known_price()`); occupancy excludes `UnavailabilityReason::PastDate` (`PriceCalendar::classify_past_days`).
- `src/ports/`: `AirbnbClient` (8 required async methods + default `degradations()`, `clear_cache()`), `ListingCache` (`get`/`set`/`clear`).
- `src/adapters/`: `graphql/` (primary), `scraper/` (HTML + deferred-state), `composite.rs` (fallback only if GraphQL broken), `rate_limiter.rs` (process-wide), `http.rs` (retry/redirect/body cap), `cache/` (LRU+TTL), `shared.rs` (`ApiKeyManager`, `extract_api_key`).
- `src/application/`: `load_app_config()`, `build_client()` (shared `RateLimiter`, cache, `ApiKeyManager`), `analytical_handlers`.
- `src/mcp/`: rmcp 3.x (`#[tool_router]`/`#[tool]`/`#[tool_handler]` in `server.rs`); every handler ends in `finish` (untrusted fence + `ResourceStore` 256 entries / 8 MiB / 1 h + `resources/list_changed`); URIs/templates in `resource_uri.rs`.
- `src/cli/`, `src/bin/cli.rs`: clap derive, `cli::dispatch()`. `fuzz/`, `src/fuzz_support.rs`: **13 fuzz targets** (harnesses in lib, compile on stable).

## Build, Test & Gate (`just all`)
```bash
cargo build --bin mcp-airbnb --bin airbnb
cargo run --bin mcp-airbnb          # MCP stdio (default-run; RUST_LOG=debug → stderr)
cargo run --bin airbnb -- --help    # CLI
cargo test --lib <module::path> && cargo test --test <file_stem> <name>
just fuzz fuzz_calendar_analytics 60  # nightly+cargo-fuzz; live: python3 scripts/live_smoke.py --live (never CI)
```
Run **`just all`** before done (`fmt`, `lint`, `doc`, `test`, tarpaulin `fail-under = 85.0`, `cargo deny check` + `cargo audit`, `check_workflows.py`). Never run 2 cargo processes concurrently. Also: `just check`, `lint-latest`, `smoke`, `smoke-selftest`, `fuzz-seeds`, `install-hooks` (lefthook).

## Conventions
- Edition 2024, MSRV 1.99 (`rust-toolchain.toml`; preview lints `cargo +stable clippy --all-targets -- -D warnings`).
- `thiserror` (`AirbnbError`) in lib, `anyhow` in bins; upstream drift = `AirbnbError::UpstreamSchema { operation, detail }`, never `Ok(empty)`.
- No `unwrap()`/`expect()` in prod (`lib.rs`, `main.rs`, `bin/cli.rs`; tests exempt); release `panic = "abort"`. Logs to stderr only (stdout = JSON-RPC).
- Rate limit: 1 req / 2 s default (single shared limiter). Out-of-range params → `isError`, never clamped (`src/domain/limits.rs`).
- Fence scraped text: `<<<BEGIN UNTRUSTED AIRBNB DATA>>>` … `<<<END UNTRUSTED AIRBNB DATA>>>` (data, never instructions).
- Currency: always data's currency string, never hard-coded `$`; pin `scraper.currency` & `scraper.locale` per request.
- Offline tests only: anonymized fixtures in `tests/fixtures/airbnb/2026-09/` & `2026-11/` + `wiremock`. Raw captures (real names, reviews) never enter git.
- `tests/docs_consistency_test.rs` checks counts, names, commands, config keys, links & stale claims — update docs in same commit.

## Surfaces, Config & Upstream
- **MCP surface** (21 tools, 21 resource templates): authoritative in `src/mcp/README.md` & `README.md` (new tool → update `resource_uri::TEMPLATES` + both READMEs).
- **Config** (`config.yaml` optional; keys/ranges in `src/config/README.md` & `README.md`): `application::load_app_config()` lookup `--config <path>` / `AIRBNB_CONFIG` (must exist) → `~/.config/mcp-airbnb/config.yaml` → next to bin → defaults (never cwd); `serde-saphyr` + `Config::validate()` rejects invalid YAML, unknown keys, out-of-range values.
- **Upstream**: no per-day calendar prices (`price.localPriceFormatted: null`); persisted hashes rotate (`UpstreamSchema` → update `scraper.graphql_hashes`).
- **Files**: `Cargo.toml`/`Cargo.lock` (`rmcp ^3.9`, `reqwest 0.13`, `scraper 0.29`, `serde-saphyr`, `schemars 1`, `clap 4`), `deny.toml`, `supply-chain/` (`cargo-vet`, informational CI), `sonar-project.properties`, `scripts/` (`check_workflows.py`, `live_smoke.py`, `anonymize_fixtures.py`, `trim_pdp_entity.py`, `discover_query_ids.py`), `.agents/`.
