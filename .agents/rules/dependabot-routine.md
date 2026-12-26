---
trigger: model_decision
description: >-
  Use when handling Dependabot Cargo PRs, cargo vet exemptions, or
  fuzz/Cargo.lock drift in mcp-airbnb.
---

# Dependabot Cargo Routine (`mcp-airbnb`)

- **`Hardening (informatif)` (`cargo vet --locked`)**: every Dependabot Cargo PR fails it because `supply-chain/` pins ~357 exact-version exemptions (`imports.lock` is empty) and Dependabot never updates `supply-chain/`. Fix on the branch: `TMPDIR=/var/tmp cargo vet regenerate exemptions` and commit.
- **Hidden `fuzz/Cargo.lock` drift**: any bump changing a requirement in root `Cargo.toml` desyncs `fuzz/Cargo.lock` (path-depends on root crate; Dependabot only watches `/`, nightly fuzz omits `--locked`, and CI `cargo audit` skips it). Verify with `TMPDIR=/var/tmp cargo metadata --locked --manifest-path fuzz/Cargo.toml` and update `fuzz/Cargo.lock` in the same branch.
- **Consolidation**: `main` branch protection is `strict` (every PR must be up to date with `main`). Prefer one consolidated `deps/bump-YYYY-MM` branch with one green commit per bump; Dependabot auto-closes superseded PRs on merge. Actions-only Dependabot PRs need none of this.
- **Local lock traps**: avoid noisy `windows-sys` churn from local `cargo update` by applying Dependabot's lock diff directly (`git diff main origin/dependabot/... -- Cargo.toml Cargo.lock | git apply`) or dropping unrelated `windows-sys`-only hunks.
