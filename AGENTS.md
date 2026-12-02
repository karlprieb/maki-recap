maki-recap is a maki Lua plugin, loaded through the maki pack system. After a chat session sits idle, it asks a model to summarize the conversation and adds the summary to the transcript as a `recap` item. `/recap` does the same on demand. The README is the canonical home for install, usage and options.

## Code guidelines

- All plugin code lives in `plugin/maki_recap.lua`. No trivial comments, minimal bloat, no unnecessary state.
- Keep the tuning constants (`TICK_MS`, `MIN_MESSAGES`, `MAX_*`) at the top of the file.
- User options are declared once, at the top level, with `maki.api.register_options`. A new option needs a `desc`, and a README table row.
- Fallible runtime operations return the `(value, err)` pair and never throw. Errors reach the user through `report`, which flashes and logs.
- Work that waits on maki (sessions, models, agents) runs inside `maki.async.spawn`. A command handler returns at once, so it spawns rather than runs.
- A failed recap must not retry until the session shows new activity. `recap` sets `checked` before any work starts, so keep it that way.
- Activity comes from autocmds only. A `"working"` status is not activity, because the recap's own agent task shows the session as working and would re-arm the gate.
- An automatic recap is skipped when the transcript text equals `summarized`, the text of the last successful recap. Set `summarized` only after the card is added, so a failed recap still retries.
- A session runs at most one recap at a time. `recap` owns the `busy` flag and its error handling, so callers only call `recap`.

## Permissions and versions

- `plugin.toml` grants exactly what the code calls. Today that is `agent` (`maki.agent.session`) and `session_read` (`maki.session.messages`). The other APIs in use are unguarded. Check the `#[lua_fn(guard = ...)]` and `require(...)` calls in maki-lua before you call a new API, and update the grant and the README together.
- `min_maki_version` is the first release that has every API the plugin calls. It is `0.7.4` because `maki.ui.chat_item` first shipped there. Raise it when the code starts to use a newer API.

## Testing

```
just check
just lint
just test
just fmt-lua
```

Cheapest first. CI runs the same checks in `.github/workflows/plugin.yml`, plus `cargo fmt --check` and `stylua --check plugin/ tests/` (stylua v2.6.0 or newer, which reads `syntax = "Luau"` from `stylua.toml`).

The tests use two layers:

- `tests/plugin.rs` loads the package in the real `maki-lua` host with `PluginHost::load_package`, passing the repo root (passing `plugin/` fails with `PackageEmpty`). It grants only what `plugin.toml` requests, so a missing permission fails here. It acts as the UI: it runs `/recap`, answers the `UiAction` requests the plugin sends, and asserts on the resulting flash. No live chat session exists in a test, so `maki.agent.session` answers "session not live", and the generate and card path is covered by the second layer.
- `tests/logic.rs` runs the plugin source in a plain Luau state against the fake `maki` global in `tests/mock.lua`. It covers the idle timing, the message filter, option handling, the card, and `/recap`, because the real host ticks every 30 seconds and idles in minutes. When the plugin starts to call a new maki API, add it to the mock in the same shape the host returns.

Assert Lua-visible effects (flashes, chat items, agent calls), not just side effects. A test should fail when the behavior it names breaks. Mutate the plugin briefly to confirm a new test can fail.

## Dependencies

- The maki dev-dependencies in `Cargo.toml` pin one maki revision, the release the plugin targets (now `v0.7.4`). Keep every maki crate on the same rev.
- `Cargo.lock` pins the transitive registry crates too. A bare rev pin lets a newer transitive crate drift in and break the host build (`monty` did exactly that). To move the pin, set the new rev, copy that maki revision's own `Cargo.lock` over ours (`git show <rev>:Cargo.lock`), then run `just check` so cargo adds only this crate's own entries.

## Layout

- `plugin/` holds the plugin entry files, loaded sorted by file name. Chunks share one environment.
- `plugin.toml` holds `min_maki_version` and the `[permissions]` request.
- `tests/` holds the host tests, the logic tests and the Lua mock.
- `justfile` has the check, lint, test and fmt-lua recipes.
- `README.md` documents install, permissions and options.

## Docs

Follow the maki docs voice: plain words, no em-dashes, no contractions, state facts once.
