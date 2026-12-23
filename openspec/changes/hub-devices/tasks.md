# Tasks

The phases run in order: most of them change `src/engine/core.rs`, so they are not file-disjoint.
Phase 7 touches only `src/supervisor.rs` and can run beside the others. Phase 3 needs phase 2 (a
list marks a hub as loaded) and phase 1 (the codes of the 503). Phase 6 needs phases 2 to 5.
Paths are relative to `crates/ucr-integration/`. The decisions and the bounds are in `design.md`;
re-verify its `file:line` references against the source first.

## 1. Error codes (`src/error.rs`, `src/protocol/outgoing.rs`, `src/entity/mod.rs`, `src/device.rs`, `src/engine/core.rs`)

- [x] 1.1 `ErrorCode` with `status`, `as_str` and `Display`; `outgoing::error` takes an `ErrorCode` and a message; the 13 literals in the core use it. Unit tests: every code has one status and its name; the error responses of today keep their status and code
- [x] 1.2 `CommandError::DeviceUnreachable` and `DeviceUnauthorized` (503); `CommandError::code` public and typed. Unit test: the table of `command_errors_map_to_status_codes` with the two new variants
- [x] 1.3 `DeviceConnection::Unauthorized`: hides the entities as `Unreachable`; `ConnectWait` ends at it; the supervisor reports it after `ConnectError::Unauthorized` (`src/supervisor.rs`). Unit tests: the entities of an unauthorized device are unavailable, and connecting after it keeps them so; `tests/supervisor.rs`: refused credentials are reported
- [x] 1.4 `Input::CommandFinished` and `Input::MediaFinished` carry the entity id (`src/entity/worker.rs`, `src/media.rs`, `src/engine/mod.rs`); the core sends `DEVICE_UNREACHABLE` or `DEVICE_UNAUTHORIZED` for `ServiceUnavailable` when the device of the entity reported so. Unit tests: unreachable, unauthorized, connected, an entity without a device, a removed entity, a variant the handler named itself

## 2. Lists (`src/engine/core.rs`, `src/engine/mod.rs`, `src/entity/handle.rs`, `src/entity/worker.rs`)

- [x] 2.1 `redefine_entity` sends nothing for the definition the entity has. Unit test that fails without the change; the test `redefining_keeps_attributes_and_subscriptions` still passes with a changed definition
- [x] 2.2 An `EntityHandle` shares its instance with its clones in a cell; a list writes the instance of a kept entity into the handle it returned. Tests in `tests/hubs.rs`: a clone made before the list is given follows; a handle of a list that is not given changes nothing
- [x] 2.3 `Core::apply_list`: the checks, removal with `replace`, add, compare, and replace of an entity with another instance, in one step; the attribute update shares its code with `Input::UpdateEntity`. Unit tests: a new entity (announced, sent to a subscriber); an unchanged list sends nothing; one changed state; a changed definition; `replace` removes and leaves other devices alone; an id of another device changes nothing; a removed hub; a Remote in standby gets it at the wake; another entity type; an entity of `add_entity` is kept with its handle and handler; an entity that was removed and is put again has a new instance; a media position gets its time as an update does
- [x] 2.4 The lane takes the registrations of a list in one message; `Command::ApplyList` in the engine: executors of new entities are kept, those of kept entities dropped, those of removed entities cancelled, media browsers and voice handlers alike; a list that is dropped before it is sent forgets its handlers. End-to-end test in `tests/hubs.rs`: a command that waits in the lane runs with the kept handler after a list
- [x] 2.5 A property test with lists (`apply` and `replace_all`) next to `remotes_and_the_driver_agree_on_the_entities`: `no_change_is_lost_while_an_answer_waits`, see 3.5

## 3. Hubs in the engine (`src/engine/core.rs`, `src/engine/mod.rs`)

- [x] 3.1 The flag `hub` of a device (`Command::AddDevice`); `refresh_wanted` takes a hub as used without a subscription, and runs when a hub is added. Unit tests: wanted without entities; wanted when added while a Remote is awake; standby, `disconnect` and `connect`; the wakes of a hub; a second Remote; an unauthenticated Remote wants nothing
- [x] 3.2 `loaded` and `loaded_once`: set by `replace_all` unless `released`; cleared when `released` is set and at each report other than `Connected`, also a repeated one (before the early return of `set_connection`). Unit tests: the scenarios of "A hub is loaded from a full list until its connection ends", a load before `Connected`, a hub without a supervisor over a standby
- [x] 3.3 Requests that wait: kept per session, `Effect::StartAnswerTimer` and `Input::AnswerTimeout`, the look at the end of a step, at most 8 per Remote, `IntegrationBuilder::refresh_wait` reaches the engine. Unit tests: answered at the load; at the limit; at once when loaded, when the wait is zero, for a hub that is unreachable or unauthorized, and for a Remote that sent `disconnect`; a hub that becomes unreachable, is removed or stops being wanted ends the wait; two hubs; two requests; the ninth request; a Remote that leaves; the filter of `get_available_entities` is kept
- [x] 3.4 The 503 for no entities and a hub that never loaded, with its code; `entity_command`, `browse_media` and `search_media` for an unknown id while a hub never loaded. Unit tests: each code and its order; an empty loaded hub gives 200; one entity gives 200; an unknown id after every hub loaded once gives 404
- [x] 3.5 No `entity_change` for a session while its entity states wait, also not for a new subscription; the answer clears `missed_changes` and sets `read_states`. Unit tests: the scenarios of "No changes are sent while the entity states wait"; a withdrawn attribute is in the answer; two waiting requests; a property test over updates, lists, subscriptions, standby and requests: every change reaches a subscribed session as an event, a replay or an answer

## 4. Refresh (`src/engine/core.rs`, `src/engine/mod.rs`, `src/hub.rs`)

- [x] 4.1 `Refresh`, `RefreshRequest`, `RefreshError`, the implementation for closures; `Command::SetRefresh`; the engine runs a refresh in a task, catches a panic, reports `Input::RefreshFinished`, and ends the task when the hub stops being loaded or is removed
- [x] 4.2 The core asks for a refresh of a wanted, loaded hub at each of the two requests, one at a time per hub, one waiting per kind. Unit tests: called once for two Remotes; not called for a hub that is not loaded; an error and a panic are answered with 200; the limit; the other kind is queued; ended with the connection

## 5. The connected Remotes (`src/remotes.rs`, `src/engine/core.rs`, `src/engine/mod.rs`, `src/integration.rs`)

- [x] 5.1 `Remotes`, `RemoteInfo`, `RemoteId`, `Subscribed`; the core keeps the `hostname` and marks the list as changed; the engine publishes it; `IntegrationHandle::remotes`, also for a handle of no running driver (`src/setup/mod.rs`, `src/setup/script.rs`). Unit tests: the scenarios of `remote-information`; an unauthenticated Remote is not listed; a step that changes nothing publishes nothing; the ids are shared when only the standby changed
- [x] 5.2 `get_localization_cfg` again at `connect` and at the end of a standby, unless one is not answered. Unit tests: both events, the unanswered case, the new language in the list

## 6. The public API (`src/hub.rs`, `src/integration.rs`, `src/lib.rs`)

- [x] 6.1 `HubHandle` with `id`, `device`, `entity_list` and `set_refresh`; `IntegrationHandle::add_hub`; `IntegrationBuilder::refresh_wait`; the exports in `src/lib.rs`
- [x] 6.2 `EntityList` with `put`, `put_media_player`, `put_voice_assistant`, `len`, `is_empty`, `apply` and `replace_all`. Unit tests: an empty id, an invalid definition and a second id fail the `put` and leave the list; an empty list; `apply` after the driver stopped
- [x] 6.3 Rustdoc with a compiled example (`no_run` where it needs a driver) on every new public item, and on `DeviceHandle::wanted`, `DeviceConnection`, `CommandError` and `EntityHandle::redefine` where they change; the module documentation of `hub` shows a whole hub driver with a supervisor

## 7. Supervisor (`src/supervisor.rs`)

- [x] 7.1 `Attempt::end` aborts the function and waits until it has stopped; the supervisor uses it before it reports. Test in `tests/supervisor.rs`: a function that is ended while it sends has sent everything before the report, and the next function starts after it stopped

## 8. End-to-end tests (`tests/hubs.rs`, with the Remote simulator)

- [x] 8.1 A hub without entities is wanted and connects; `get_available_entities` waits for the first load and lists the entities
- [x] 8.2 The wake-up sequence: `enter_standby`, `exit_standby` and `get_entity_states` held back and delivered at once, as in `tests/supervisor.rs`, on one and on four threads; the answer comes after the new list and has the new state; no `entity_change` before it
- [x] 8.3 A slow hub: the answer at the limit with the old states, the change as an event afterwards; a short `refresh_wait` keeps the test fast
- [x] 8.4 A hub that never loads and a hub that is empty: 503 with `ENTITIES_LOADING`, `DEVICE_UNREACHABLE`, `DEVICE_UNAUTHORIZED`, and 200 with an empty list; a command for an unknown entity meanwhile
- [x] 8.5 Two hubs: one loaded and one that never loads; both loading
- [x] 8.6 A list of 2000 entities with three Remotes, one subscribed to all and one in standby: the counts of events, all stay connected; the same list again sends nothing; ten changed entities send ten events; a Remote that does not read during the list and reads afterwards stays connected; the measured times are printed
- [x] 8.7 A refresh function that adds an entity; `remotes()` with two Remotes; a command for an unreachable hub gets `DEVICE_UNREACHABLE`; `tests/contract.rs` needs no change: the shape of an error response is the same

## 9. Documentation

- [x] 9.1 `docs/book/hubs.md` with its entry in `SUMMARY.md`: when a driver is a hub; adding one; the lifecycle (wanted, wake, connect, load, release); `replace_all` and `apply`, and what to do while a hub starts up; the wake-up sequence step by step; what Remotes see (the wait, the limit, the 503 and its codes); handlers and handles of listed entities; the refresh function; the connected Remotes; limits and measured numbers; testing. Imaginary product names only
- [x] 9.2 `docs/book/devices.md` (a hub is wanted without a subscription; `Unauthorized`; a link to the chapter), `docs/book/entities.md` (`redefine` with the same definition; the new `CommandError` variants and the code column of the error table; lists), `docs/book/porting.md` (a section for hub drivers: no handler for the two requests, the list in place of the two pools; error codes)
- [x] 9.3 Example `examples/hub.rs` with a simulated hub and its `[[example]]` entry: a supervisor, a full list at each connection, pushed changes, and a refresh function for devices the hub does not tell about. `apply` is shown in the book, not in the example
- [x] 9.4 `CHANGELOG.md`: `### Added` for hubs, lists, the refresh, `remotes()` and the error codes; `### Changed` for `redefine`, the finer code of an unavailable device, the 503 for an unknown entity while a hub loads, and the supervisor's report of refused credentials

## 10. Gates and numbers

- [x] 10.1 `cargo clean` first; build with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`
- [x] 10.2 `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --all-features -- -D warnings` and with `--no-default-features`; `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features -p ucr-integration`; `cargo test --workspace --all-features`; `mdbook build -d <a scratch directory>`; `openspec validate --all --strict`
- [x] 10.3 Measure a list of 2000 entities with three Remotes: the time of the step, of an unchanged list, and until the last Remote has read; put the numbers into `design.md` (Bounds) and the book
- [x] 10.4 `cargo clean` after the gates passed

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
- The maintainers add the list of error codes to the Integration API (`design.md`, decision 9).
- Check on a Remote with the ported Home Assistant driver: the wake-up, a start, and 2000 entities.
