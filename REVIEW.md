# Review guidelines

What matters to the reviewer (Claude Code Review or `/code-review`) in this repo.

## Always Important
- Real personal data (names, reviews, host details) in git: fixtures must be
  anonymized, raw captures never committed.
- Scraped text reaching the model outside the
  `<<<BEGIN UNTRUSTED AIRBNB DATA>>>` fence.
- Anything written to stdout other than MCP JSON-RPC (logs go to stderr).
- A request path that bypasses the single shared `RateLimiter`.
- Upstream drift turned into `Ok(empty)` instead of `AirbnbError::UpstreamSchema`.
- Out-of-range parameters clamped instead of rejected with `isError`.
- `unwrap()`/`expect()` in production code, or hard-coded `$` instead of the
  data's currency.
- I/O entering `src/domain/`.
- A test that hits live Airbnb, or a test weakened to make CI pass.
- Tool or resource changes without matching docs (`tests/docs_consistency_test.rs`).

## Form
- Every behaviour claim cites a file and line.
- Check a pattern across every tool and both adapters (GraphQL and scraper),
  not only where the diff touches.

## Skip
- `Cargo.lock`, `target/`, generated files, fixture payloads (review only their anonymization).

## Style
Style is a Nit. Report five at most per review.
