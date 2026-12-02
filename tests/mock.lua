-- A fake `maki` global for driving the plugin's timing logic without a host.
-- `load_plugin` is provided by tests/logic.rs and runs plugin/maki_recap.lua.

now = 1000000
items, flashed, warns, prompts, agent_calls = {}, {}, {}, {}, {}
live, msgs = {}, {}
prompt_results = {}
tier_model = { spec = "prov/cheap" }
current_session = "s1"

local autocmds, commands, tasks = {}, {}, {}
-- set to make sess:prompt park until resume_last() runs, like a real model call
park_prompts = false

maki = {
  uv = {
    gettimeofday = function()
      return now // 1000, (now % 1000) * 1000
    end,
  },
  log = {
    warn = function(m)
      warns[#warns + 1] = m
    end,
  },
  ui = {
    flash = function(m)
      flashed[#flashed + 1] = m
    end,
    chat_item = function(o)
      items[#items + 1] = o
    end,
  },
  api = {
    register_options = function(spec)
      local merged = {}
      for k, s in pairs(spec) do
        merged[k] = s.default
      end
      for k, v in pairs(OPTS or {}) do
        assert(spec[k], "unknown option " .. k)
        merged[k] = v
      end
      return merged
    end,
    create_autocmd = function(events, o)
      for _, e in ipairs(type(events) == "table" and events or { events }) do
        autocmds[e] = o.callback
      end
    end,
    register_command = function(spec)
      commands[spec.name] = spec.handler
    end,
  },
  async = {
    spawn = function(fn)
      local co = coroutine.create(fn)
      tasks[#tasks + 1] = co
      assert(coroutine.resume(co))
    end,
    sleep = function()
      coroutine.yield()
    end,
  },
  session = {
    live = function()
      return live
    end,
    current = function()
      if not current_session then
        return nil, "no focused session"
      end
      return current_session
    end,
    messages = function(o)
      assert(o.last == 150)
      local m = msgs[o.session]
      if not m then
        return nil, "no such session"
      end
      return m
    end,
  },
  model = {
    tier = function(name)
      assert(name == "compaction")
      return tier_model
    end,
  },
  agent = {
    session = function(o)
      agent_calls[#agent_calls + 1] = o
      if AGENT_ERR then
        return nil, AGENT_ERR
      end
      return {
        prompt = function(_, text)
          prompts[#prompts + 1] = text
          if park_prompts then
            coroutine.yield()
          end
          local r = table.remove(prompt_results, 1)
          if r == nil then
            return nil, "unscripted prompt"
          end
          return { text = r }
        end,
        close = function() end,
      }
    end,
  },
}

-- Runs one iteration of the plugin's tick loop: tasks[1] is parked in sleep.
function tick()
  assert(coroutine.resume(tasks[1]))
end

-- Resumes the newest spawned task, a /recap parked in its model call.
function resume_last()
  assert(coroutine.resume(tasks[#tasks]))
end

function fire(event, sid)
  autocmds[event]({ data = { session_id = sid } })
end

function run_command(name)
  commands[name]({ fargs = {} })
end

-- the plugin's default idle_minutes
IDLE = 15

function idle()
  minutes(IDLE)
end

function minutes(n)
  now = now + n * 60000
end

function msg(role, text, extra)
  local m = { role = role, kind = "turn", content = { { type = "text", text = text } } }
  for k, v in pairs(extra or {}) do
    m[k] = v
  end
  return m
end

function chat(n)
  local out = {}
  for i = 1, n do
    out[i] = msg(i % 2 == 1 and "user" or "assistant", "line " .. i)
  end
  return out
end

-- Seeds an idle session with history, ticks once so the plugin sees it, then
-- lets it go idle past the threshold.
function idle_session(sid, history)
  msgs[sid] = history or chat(4)
  live = { { id = sid, status = "idle" } }
  tick()
  idle()
end
