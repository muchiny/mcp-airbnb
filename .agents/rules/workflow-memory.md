---
trigger: always_on
description: "Project workflow conventions: full PR check-runs (including SonarCloud), script security hygiene, advisory clippy, and merge routines."
---

# Workflow Memory (`mcp-airbnb`)

- **CI green means ALL PR check runs**: never declare PR CI green from `gh run view`/`gh run watch` alone (those cover Actions only). Read every check run on the exact PR head SHA (`gh api repos/<owner>/<repo>/commits/<sha>/check-runs` or GitHub MCP) including external `SonarCloud` and `SonarCloud Code Analysis` quality-gate checks, and report skipped jobs (e.g. `Fuzz Testing`).
- **SonarCloud hygiene (`scripts/` is in `sonar.sources`)**: never open a raw CLI path argument directly in Python scripts (`pythonsecurity:S2083`/`S8707`); use a `realpath` confinement check (`confined_path()` in `scripts/live_smoke.py`) or read stdin and derive the output path from validated flags (`scripts/trim_pdp_entity.py`). Never mark Sonar issues accepted/false-positive unilaterally — fix the code.
- **Advisory clippy (`Clippy (latest stable, advisory)`)**: runs floating runner `stable` with `continue-on-error`. Before blaming a PR, check the latest `main` run; name the job, say since when it fails, and offer the fix (and grep integration tests for the same lint pattern).
- **« J'ai validé » after opening a PR**: means the user merged the PR on GitHub. Check PR state first (`gh pr view` / GitHub MCP); if merged, switch to `main`, `git pull --ff-only`, delete the merged local branch, watch the merge-commit CI, and report every check. Do not treat it as an answer to other pending questions.
- **Lead with the diagnosis**: for any listing/market audit or comparison requested by the user, include the user's own listing/object in scope from the start and open the final answer with a ranked verdict (what is wrong, what is not, what to change first), followed by supporting data.
