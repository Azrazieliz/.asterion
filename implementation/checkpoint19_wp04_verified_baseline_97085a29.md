# WP04 integration baseline: 97085a29

Source pin: `97085a294c13c8c755a075f656f74e7744784345` on `implementation/wp04-geometry-motion`. This is a verification record, not a source change, acceptance result, or WP09 handoff.

[GitHub Actions run 48604451615](https://github.com/Azrazieliz/.asterion/actions/runs/48604451615) checked out that exact source pin:

- [Native regression and qualification job](https://github.com/Azrazieliz/.asterion/actions/runs/48604451615/job/149359349426): native **1,415 passed, 0 failed, 0 ignored, 0 filtered**; the corrected complete water/tracer recovery test passed. Native synthetic Knowledge: **25 passed**.
- Native-backed Python: **413 passed, 30 subtests passed**, and **96 blocked** with `unacquired_acceptance_case`. The latter are reported as failures by pytest, so the combined job is red. Do not waive these cases or count the synthetic source regressions as evidence.
- [Independent fixed-grid job](https://github.com/Azrazieliz/.asterion/actions/runs/48604451615/job/149359349836): **15 passed**.
- Run artifacts: native phase `16434265464`; complete regression diagnostics `16433153472`. Artifact IDs are from the GitHub API; test counts were checked against job logs.

## Integrating follow-up work

1. Compare each candidate to the current canonical head and confirm the candidate covers only its assigned scope. Preserve parallel ancestry; do not force-update the shared branch.
2. Require targeted positive and adverse proof for each claimed source requirement. Keep each frozen coverage ID open until its actual source behavior is traced and verified; the clean native baseline alone does not close ASRC-008 or the WP04 parts of ASRC-012/013.
3. Re-run the exact integrated source commit, not a sibling or a documentation-only pin. Separate the native, synthetic Knowledge, and ordinary Python results from missing external qualification inputs.
4. Keep independently enrolled signed originals and any required device runs as separate acceptance work. Preserve provenance and independent evaluator assignments. Do not promote the package as qualified or hand it to WP09 as a validated release until the applicable gates are met.
