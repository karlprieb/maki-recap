<p align="center">
  <img src="assets/banner.webp" alt="maki-recap" width="100%" style="border-radius: 7px">
</p>

# maki-recap

A maki plugin that writes a short recap card into a chat after it sits idle. It is a port of the pi `recap` extension (nicknisi/pi-extensions).

When a chat session has been idle for `idle_minutes` and holds at least four messages with text, the plugin asks a model to summarize the conversation in up to three sentences and adds the result to the transcript as a `recap` item. The model sees the newest 150 messages, cut to their newest 20,000 characters of text. It writes one recap per idle stretch. New activity in the session starts a new stretch, but the plugin skips the recap when the transcript has not changed since the last one, for example after you only switched tabs. If the recap fails, the plugin flashes the error once and waits for new activity before it tries again.

`/recap` writes a recap of the focused session right away, with no idle or length check. It still needs one message with text, and it refuses while a recap of that session is running.

## Install

Requires maki 0.7.4 or newer. In `init.lua`:

```lua
maki.pack.add({
  { src = "https://github.com/karlprieb/maki-recap", version = "main" },
})
```

The plugin requests two permissions:

- `agent` to run the model that writes the recap.
- `session_read` to read the transcript it summarizes.

## Configuration

Options go under `plugins["maki-recap"]` in `maki.setup`. The key is the package name, so it changes if you give `maki.pack.add` a different `name`:

```lua
maki.setup({
  plugins = {
    ["maki-recap"] = {
      idle_minutes = 15,
      model = "compaction",
      thinking = "off",
    },
  },
})
```

| Option | Default | Description |
| --- | --- | --- |
| `idle_minutes` | `15` | Minutes a session stays idle before a recap is written. At least 1. |
| `model` | `"compaction"` | `"compaction"` uses the compaction tier model, `"session"` uses the chat model, any other value is a `provider/model` spec. Falls back to the chat model when no compaction tier model exists. |
| `thinking` | `"off"` | Thinking setting for the recap: `"off"`, `"adaptive"`, an effort level such as `"low"`, or a token budget such as `"2048"`. maki caps it at the chat setting and at what the model supports. An invalid value shows as an error when a recap runs, not at load. |

## Development

```
just check
just lint
just test
just fmt-lua
```

`tests/plugin.rs` loads the plugin in the real maki host with only the permissions `plugin.toml` grants. `tests/logic.rs` drives the idle timing against a fake `maki` global in `tests/mock.lua`, because the real host ticks every 30 seconds.
