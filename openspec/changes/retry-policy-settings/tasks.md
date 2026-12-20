# Tasks

The phases touch the same file (`supervisor.rs`) and run in order: phase 2 needs the policy of
phase 1, phase 3 documents both.

## 1. The policy (`crates/ucr-integration/src/supervisor.rs`)

- [ ] 1.1 `RetryPolicy` gets the field `factor` (2.0 in `Default`) and the getter `factor()`; verify with the default test, extended by the factor
- [ ] 1.2 `with_backoff`, `with_factor`, `with_jitter`, `with_stable_after` with the clamps and the `NaN` rule of the design; verify with unit tests: each override keeps the parameters it does not set; initial below 50 ms, max below initial, factor 0.5 and `-inf`, jitter -0.5, 1.5 and `±inf`; `NaN` for factor and jitter leaves the value as it was, also after an earlier override; `RetryPolicy::default()` still has the library's numbers after a policy was built from it
- [ ] 1.3 `delay` with the factor, without the cap of 32 on the exponent, at least `min_gap`, the maximum when the result does not fit a `Duration`; verify with unit tests: factors 1.0 (always the initial delay), 1.5 (500, 750, 1125, 1687.5 ms) and 3.0 (500, 1500, 4500, 13500, 30000 ms); a factor close to 1.0 reaches the maximum; factor `+inf` (the initial delay, then the maximum); jitter 0 (no shortening for any sample) and 1 (the floor of 50 ms for a sample close to 1); `Duration::MAX` as initial and max with `failed` 1 and `u32::MAX`; the existing delay tests pass unchanged
- [ ] 1.4 Rustdoc of `RetryPolicy` ("to read and to set"), of `factor` and of each `with_` method, with the bound and what happens beyond it, and a doc example for a driver with its own state machine (500 ms, 5 s, factor 2); verify with `cargo test --doc` and the `cargo doc` gate

## 2. The supervisor (`crates/ucr-integration/src/supervisor.rs`, `crates/ucr-integration/tests/supervisor.rs`)

- [ ] 2.1 `Supervisor::policy(policy)`; `backoff` and `stable_after` change the policy with `with_backoff` and `with_stable_after`; rustdoc of all three says which wins (the last call, for the fields it sets); verify with a unit test that `policy` then `backoff` keeps the factor, jitter and stable uptime of the policy
- [ ] 2.2 The wait before the next attempt uses `checked_add`; without a deadline it waits for a wake or a retry; verify with an end-to-end test: `Duration::MAX` as both delays, a connect function that fails, no panic, and a `retry` makes the next attempt
- [ ] 2.3 End-to-end tests with the test Remote for the scenarios of the spec: a policy with a growth factor of three (second attempt after about the initial delay, third after about three times that); `policy` followed by `backoff`; the existing 13 tests pass unchanged, which shows that `backoff` and `stable_after` behave as before
- [ ] 2.4 The module documentation of `supervisor` ("When it tries again"): the growth factor, `Supervisor::policy`, and that a driver with its own state machine sets its own policy; verify with the `cargo doc` gate

## 3. Book and changelog

- [ ] 3.1 `docs/book/devices.md`: "When it tries again" names the factor and the jitter as settings and adds `policy(policy)` to the table; "Retrying without a supervisor" shows a policy with overrides, says that unset parameters keep the library's default and follow it when it changes, and that the 50 ms gap cannot be set; verify by reading the page against the rustdoc
- [ ] 3.2 `docs/book/porting.md`: one sentence that a driver with its own connection handling retries with `supervisor::RetryPolicy` and can set its parameters; verify by reading the page
- [ ] 3.3 `CHANGELOG.md` under `### Added`: `RetryPolicy::factor`, the `with_` overrides, `Supervisor::policy`, the clamps and the 50 ms floor; under `### Fixed`: the supervisor no longer panics on a delay too long for its timer; verify that the entry names the pull request

## 4. Gates

- [ ] 4.1 Run the verification of the project context: `cargo fmt --all -- --check`; `cargo clippy --all-targets -- -D warnings` and `cargo test`, each also with `--no-default-features` and `--all-features`; `cargo +1.92.0 check --lib`; `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`; `npx @fission-ai/openspec@2.4.1 validate --all --strict`

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
