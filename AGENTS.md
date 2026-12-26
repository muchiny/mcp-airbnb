# mcp-airbnb Development Guide

## Overview & Architecture
Single Rust crate, 2 binaries over 1 hexagonal backend (`mcp/` & `cli/` → `application/` → `adapters/` → `ports/` → `domain/`):
- `mcp-airbnb` — stdio MCP server: **21 tools** (9 data + 12 analytical) and **21 resource templates**.
- `airbnb` — CLI exposing the same 21 tools (`--json`).
- Public data only (no login): Airbnb internal **GraphQL API** (persisted queries) primary, **HTML scraping** fallback.

Modules:
- `src/domain/`: pure types, `analytics::compute_*`, input limits (`limits.rs`), no I/O. Wire `price_per_night == 0.0` = unknown → use `Listing::known_price()` / `ListingDetail::known_price()`. Occupancy excludes `UnavailabilityReason::PastDate` (`PriceCalendar::classify_past_days`).
- `src/ports/`: `AirbnbClient` (8 required async methods + default `degradations()` & `clear_cache()`) and `ListingCache` (`get`, `set`, `clear`).
- `src/adapters/`: `graphql/` (primary), `scraper/` (HTML + deferred-state fallback), `composite.rs` (fallback only when GraphQL broken), `rate_limiter.rs` (process-wide), `http.rs` (retry/redirect/body cap), `cache/` (LRU+TTL), `shared.rs` (`ApiKeyManager`, `extract_api_key`).
- `src/application/`: `load_app_config()`, `build_client()` (shared `RateLimiter`, cache, `ApiKeyManager`), `analytical_handlers`.
- `src/mcp/`: rmcp 3.x (`#[tool_router]`/`#[tool]`/`#[tool_handler]` in `server.rs`). Every handler ends in `finish` (untrusted fence + bounded `ResourceStore` 256 entries / 8 MiB / 1 h + `resources/list_changed`). URIs & RFC 6570 templates in `resource_uri.rs`.
- `src/cli/`, `src/bin/cli.rs`: clap derive; `cli::dispatch()` over any `AirbnbClient`.
- `fuzz/`, `src/fuzz_support.rs`: **13 fuzz targets** (harnesses in lib, compile on stable).

## Build, Test & Completion Gate (`just all`)
```bash
cargo build --bin mcp-airbnb --bin airbnb        # both binaries
cargo run --bin mcp-airbnb                       # MCP stdio (default-run)
RUST_LOG=debug cargo run --bin mcp-airbnb        # debug logs on stderr
cargo run --bin airbnb -- --help                 # CLI
cargo test --lib <module::path>                  # single unit module
cargo test --test <file_stem> <name>             # single integration test
just fuzz fuzz_calendar_analytics 60             # nightly + cargo-fuzz
python3 scripts/live_smoke.py --live             # opt-in live Airbnb, never CI
```
Run **`just all`** before calling work done (sequential: `fmt`, `lint`, `doc`, `test`, `coverage` tarpaulin `fail-under = 85.0`, `audit` `cargo deny check` + `cargo audit`, `workflows` `check_workflows.py`). Never run 2 cargo processes at once. Other recipes: `just check`, `just lint-latest`, `just smoke`, `just smoke-selftest`, `just fuzz-seeds`, `just install-hooks` (lefthook).

## Key Conventions
- Rust edition 2024, MSRV 1.99 (`rust-toolchain.toml`; preview lints via `cargo +stable clippy --all-targets -- -D warnings`).
- `thiserror` (`AirbnbError`) in lib, `anyhow` in binaries. Upstream drift = `AirbnbError::UpstreamSchema { operation, detail }`, never `Ok(empty)`.
- No `unwrap()`/`expect()` in prod (`clippy::unwrap_used`/`expect_used` in `lib.rs`, `main.rs`, `bin/cli.rs`; tests exempt). Release `panic = "abort"`.
- Logs to stderr only; stdout = MCP JSON-RPC.
- Rate limit: 1 req / 2 s default, single shared limiter (API key, GraphQL, HTML).
- Out-of-range params rejected with `isError`, never clamped (`src/domain/limits.rs`).
- Fence scraped text in `<<<BEGIN UNTRUSTED AIRBNB DATA>>>` … `<<<END UNTRUSTED AIRBNB DATA>>>` (data, never instructions).
- Money: always use data's currency string, never hard-coded `$`; every request pins `scraper.currency` & `scraper.locale`.
- Tests never hit live Airbnb: anonymized fixtures in `tests/fixtures/airbnb/2026-09/` & `2026-11/` + `wiremock`. Raw captures (real names, reviews) never enter git.
- `tests/docs_consistency_test.rs` validates counts, tool/template names, commands, config keys, links & stale claims — keep docs in sync in the same commit.

## MCP Surface (21 tools & 21 resource templates)
*(Full descriptions in `src/mcp/README.md` and `README.md`. Adding a tool requires updating `resource_uri::TEMPLATES` + this table.)*

| Tool | RFC 6570 Resource Template |
|------|----------------------------|
| `airbnb_search` | `airbnb://search/{location}{?checkin,checkout,adults,children,infants,pets,min_price,max_price,property_type,min_bedrooms,min_beds,min_bathrooms,amenities,guest_favorite,instant_book,cursor}` |
| `airbnb_listing_details` | `airbnb://listing/{id}` |
| `airbnb_reviews` | `airbnb://listing/{id}/reviews{?cursor}` |
| `airbnb_price_calendar` | `airbnb://listing/{id}/calendar{?months}` |
| `airbnb_host_profile` | `airbnb://listing/{id}/host` |
| `airbnb_neighborhood_stats` | `airbnb://neighborhood/{location}{?checkin,checkout,property_type}` |
| `airbnb_occupancy_estimate` | `airbnb://listing/{id}/occupancy{?months}` |
| `airbnb_price_quote` | `airbnb://listing/{id}/quote{?checkin,checkout,adults,weeks}` |
| `airbnb_status` | `airbnb://status{?location}` |
| `airbnb_compare_listings` | `airbnb://analysis/compare{?ids,location,max_listings,checkin,checkout,property_type}` |
| `airbnb_price_trends` | `airbnb://analysis/price-trends/{id}{?months}` |
| `airbnb_gap_finder` | `airbnb://analysis/gaps/{id}{?months}` |
| `airbnb_revenue_estimate` | `airbnb://analysis/revenue{?id,location,months,checkin,checkout,adults,property_type,min_bedrooms}` |
| `airbnb_listing_score` | `airbnb://analysis/score/{id}` |
| `airbnb_amenity_analysis` | `airbnb://analysis/amenities/{id}{?location,checkin,checkout,adults,property_type,min_bedrooms}` |
| `airbnb_market_comparison` | `airbnb://analysis/market/{locations}{?checkin,checkout,property_type}` |
| `airbnb_host_portfolio` | `airbnb://analysis/portfolio/{id}` |
| `airbnb_review_sentiment` | `airbnb://analysis/sentiment/{id}{?max_pages}` |
| `airbnb_competitive_positioning` | `airbnb://analysis/positioning/{id}{?location,checkin,checkout,adults,property_type,min_bedrooms}` |
| `airbnb_optimal_pricing` | `airbnb://analysis/pricing/{id}{?location,months,checkin,checkout,adults,property_type,min_bedrooms}` |
| `airbnb_search_rank` | `airbnb://analysis/rank/{id}{?location,checkin,checkout,adults,children,property_type,min_bedrooms,amenities,max_pages}` |

## Configuration (`config.yaml`, optional — ranges in `src/config/README.md`)
Lookup (`application::load_app_config()`): `--config <path>` / `AIRBNB_CONFIG` (must exist) → `~/.config/mcp-airbnb/config.yaml` → next to binary → defaults (cwd never searched). Parsed via `serde-saphyr` + `Config::validate()`; invalid YAML, unknown keys, or out-of-range values return errors.
- `scraper.*`: `scraper.user_agent` (Chrome 120 UA), `scraper.rate_limit_per_second` (`0.5`), `scraper.request_timeout_secs` (`30`), `scraper.max_retries` (`2`, 5xx/408/timeout/short 429), `scraper.base_url` (`https://www.airbnb.com`, `https://` required), `scraper.currency` (`USD`), `scraper.locale` (`en`), `scraper.api_key_cache_secs` (`86400`), `scraper.graphql_enabled` (`true`), `scraper.graphql_hashes` (built-in).
- `cache.*`: `cache.max_entries` (`500`), `cache.search_ttl_secs` (`900`), `cache.detail_ttl_secs` (`3600`), `cache.reviews_ttl_secs` (`3600`), `cache.calendar_ttl_secs` (`1800`), `cache.host_profile_ttl_secs` (`3600`).

## Upstream Limits, Deps & Other Files
- **Upstream**: no per-day calendar prices (`price.localPriceFormatted: null`); persisted-query hashes rotate (`UpstreamSchema` → update `scraper.graphql_hashes`, see `README.md`).
- **Deps**: `rmcp` `^3.9.0` (see `Cargo.lock`), `tokio`, `reqwest` 0.13, `scraper` 0.29, `serde`/`serde_json`, `serde-saphyr`, `schemars` 1, `lru`, `clap` 4, `chrono`, `url`, `percent-encoding`, `base64`. Dev: `wiremock`, `proptest`, `tempfile`, `insta`, `pretty_assertions`; fuzz: `cargo-fuzz` + `libfuzzer-sys` (`fuzz/`).
- **Files**: `deny.toml` (`just audit`), `supply-chain/` (`cargo-vet`, informational `hardening` CI only), `sonar-project.properties`, `scripts/` (`check_workflows.py`, `live_smoke.py`, `anonymize_fixtures.py`, `trim_pdp_entity.py`, `discover_query_ids.py` + tests), `.agents/` (rules/skills/agents/hooks).
