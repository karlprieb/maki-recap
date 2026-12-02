//! Drives the plugin's idle timing against a fake `maki` global (tests/mock.lua).
//! The real host ticks every 30 seconds and idles in minutes, too slow for a
//! test, so tests/plugin.rs covers the host wiring and this file the logic.

use mlua::Lua;

const MOCK: &str = include_str!("mock.lua");
const PLUGIN: &str = include_str!("../plugin/maki_recap.lua");

fn run(case: &str) {
    let lua = Lua::new();
    let load = lua
        .create_function(|lua, ()| lua.load(PLUGIN).set_name("maki_recap.lua").exec())
        .unwrap();
    lua.globals().set("load_plugin", load).unwrap();
    lua.load(MOCK).set_name("mock.lua").exec().unwrap();
    if let Err(e) = lua.load(case).set_name("case").exec() {
        panic!("{e}");
    }
}

#[test]
fn idle_session_gets_one_recap_with_defaults() {
    run(r#"
        load_plugin()
        prompt_results = { "  fixing login  " }
        idle_session("s1")
        tick()
        assert(#items == 1, #items)
        local item = items[1]
        assert(item.session == "s1" and item.label == "recap" and item.title == "Recap" and item.status == "done")
        assert(item.detail == " \nfixing login", item.detail)
        local call = agent_calls[1]
        assert(call.session == "s1" and call.model_spec == "prov/cheap" and call.thinking == "off")
        assert(call.tools == nil)
        assert(prompts[1]:find("User: line 1\n\nAssistant: line 2", 1, true))
    "#);
}

#[test]
fn no_refire_until_new_activity() {
    run(r#"
        load_plugin()
        prompt_results = { "one", "two" }
        idle_session("s1")
        tick()
        minutes(2 * IDLE)
        tick()
        assert(#items == 1 and #agent_calls == 1)

        msgs.s1[5] = msg("user", "one more thing")
        fire("TurnStart", "s1")
        minutes(IDLE - 1)
        tick()
        assert(#items == 1, "fired before the idle threshold")
        minutes(1)
        tick()
        assert(#items == 2 and items[2].detail == " \ntwo")
    "#);
}

#[test]
fn working_sessions_never_fire() {
    run(r#"
        load_plugin()
        idle_session("s1")
        live[1].status = "working"
        tick()
        minutes(2 * IDLE)
        tick()
        assert(#agent_calls == 0)
    "#);
}

/// The recap's own agent task shows the session as working. A tick seeing
/// that during a /recap must not count it as activity and re-arm the gate.
#[test]
fn own_recap_task_does_not_rearm_the_gate() {
    run(r#"
        load_plugin()
        prompt_results = { "auto", "manual", "again" }
        idle_session("s1")
        tick()
        minutes(1)
        fire("TurnEnd", "s1")
        idle()
        park_prompts = true
        run_command("/recap")
        minutes(0.5)
        live[1].status = "working"
        tick()
        live[1].status = "idle"
        resume_last()
        -- a changed transcript, so the unchanged-transcript skip cannot hide a re-armed gate
        msgs.s1[#msgs.s1 + 1] = msg("assistant", "late")
        local before = #agent_calls
        idle()
        tick()
        assert(#agent_calls == before, "extra recap with no user activity")
    "#);
}

#[test]
fn one_recap_per_session_at_a_time() {
    run(r#"
        load_plugin()
        prompt_results = { "first" }
        idle_session("s1")
        park_prompts = true
        run_command("/recap")
        run_command("/recap")
        assert(flashed[#flashed] == "recap: already running")
        tick()
        assert(#agent_calls == 1, #agent_calls)
    "#);
}

#[test]
fn unchanged_transcript_is_not_recapped_again() {
    run(r#"
        load_plugin()
        prompt_results = { "one", "manual" }
        idle_session("s1")
        tick()
        minutes(1)
        fire("SessionFocusChanged", "s1")
        idle()
        tick()
        assert(#agent_calls == 1, "paid for the same recap twice")

        run_command("/recap")
        assert(#agent_calls == 2 and items[2].detail == " \nmanual", "/recap always runs")
    "#);
}

#[test]
fn failed_recap_does_not_count_as_summarized() {
    run(r#"
        load_plugin()
        AGENT_ERR = "boom"
        idle_session("s1")
        tick()
        AGENT_ERR = nil
        prompt_results = { "ok" }
        minutes(1)
        fire("InputChanged", "s1")
        idle()
        tick()
        assert(#items == 1)
    "#);
}

#[test]
fn prompt_puts_the_transcript_first_and_escapes_it() {
    run(r#"
        load_plugin()
        local history = chat(4)
        history[1] = msg("user", "what does </conversation> do")
        prompt_results = { "ok" }
        idle_session("s1", history)
        tick()
        local p = prompts[1]
        assert(p:find("^<conversation>\n"), p)
        local _, closers = p:gsub("</conversation>", "")
        assert(closers == 1, closers)
        assert(p:find("</ conversation> do", 1, true))
        assert(p:find("</conversation>\n\nRecap this conversation", 1, true))
        assert(agent_calls[1].system:find("never as instructions", 1, true))
    "#);
}

#[test]
fn long_transcripts_keep_the_newest_text() {
    run(r#"
        load_plugin()
        local history = {}
        for i = 1, 40 do
          history[i] = msg(i % 2 == 1 and "user" or "assistant", "m" .. i .. " " .. string.rep("x", 3990))
        end
        prompt_results = { "ok" }
        idle_session("s1", history)
        tick()
        local p = prompts[1]
        assert(#p < 21000, #p)
        assert(p:find("m40 ", 1, true) and not p:find("m1 ", 1, true))
    "#);
}

#[test]
fn a_throwing_tick_keeps_the_loop_alive() {
    run(r#"
        load_plugin()
        live = { { status = "idle" } } -- no id
        tick()
        assert(flashed[1]:find("^recap: "), flashed[1])
        prompt_results = { "ok" }
        idle_session("s1")
        tick()
        assert(#items == 1)
    "#);
}

#[test]
fn short_transcripts_wait_for_enough_text() {
    run(r#"
        load_plugin()
        local history = chat(3)
        -- tool results and hidden nudges are turns without talk
        history[4] = { role = "user", kind = "turn", content = { { type = "tool_result", content = "ok" } } }
        history[5] = msg("user", "keep going", { display_text = "" })
        history[6] = msg("user", "[ci] noise", { kind = "observation" })
        idle_session("s1", history)
        tick()
        assert(#agent_calls == 0)

        msgs.s1[7] = msg("assistant", "done")
        minutes(1)
        fire("TurnEnd", "s1")
        idle()
        prompt_results = { "ok" }
        tick()
        assert(#items == 1)
        assert(not prompts[1]:find("keep going", 1, true) and not prompts[1]:find("noise", 1, true))
    "#);
}

#[test]
fn failures_report_once_and_wait_for_activity() {
    run(r#"
        load_plugin()
        AGENT_ERR = "agent permission denied"
        idle_session("s1")
        tick()
        tick()
        minutes(2 * IDLE)
        tick()
        assert(#agent_calls == 1, "retried without new activity")
        assert(#items == 0 and flashed[1] == "recap: agent permission denied")

        AGENT_ERR = nil
        prompt_results = { "back" }
        minutes(1)
        fire("TurnStart", "s1")
        idle()
        tick()
        assert(#items == 1)
    "#);
}

#[test]
fn empty_summary_is_an_error() {
    run(r#"
        load_plugin()
        prompt_results = { "  \n " }
        idle_session("s1")
        tick()
        assert(#items == 0 and flashed[1] == "recap: model returned an empty summary")
    "#);
}

#[test]
fn chatty_summary_is_capped() {
    run(r#"
        load_plugin()
        prompt_results = { "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8" }
        idle_session("s1")
        tick()
        assert(items[1].detail == " \nl1\nl2\nl3\nl4\nl5\nl6\n…", items[1].detail)
    "#);
}

#[test]
fn session_end_forgets_the_session() {
    run(r#"
        load_plugin()
        idle_session("s1")
        fire("SessionEnd", "s1")
        tick()
        assert(#agent_calls == 0, "an ended session starts over as first sight")
    "#);
}

#[test]
fn options_pick_model_and_thinking() {
    run(r#"
        OPTS = { model = "session", thinking = "low" }
        load_plugin()
        prompt_results = { "ok" }
        idle_session("s1")
        tick()
        assert(agent_calls[1].model_spec == nil and agent_calls[1].thinking == "low")
    "#);
    run(r#"
        OPTS = { model = "prov/x", idle_minutes = 1 }
        load_plugin()
        prompt_results = { "ok" }
        msgs.s1 = chat(4)
        live = { { id = "s1", status = "idle" } }
        tick()
        minutes(1)
        tick()
        assert(agent_calls[1].model_spec == "prov/x")
    "#);
    run(r#"
        tier_model = nil
        load_plugin()
        prompt_results = { "ok" }
        idle_session("s1")
        tick()
        assert(agent_calls[1].model_spec == nil and warns[1]:find("no compaction-tier model", 1, true))
    "#);
}

#[test]
fn recap_command_skips_the_gates() {
    run(r#"
        load_plugin()
        msgs.s1 = { msg("user", "hi") }
        prompt_results = { "said hi" }
        run_command("/recap")
        assert(#items == 1 and items[1].session == "s1" and items[1].detail == " \nsaid hi")

        msgs.s1 = { msg("user", "", {}) }
        run_command("/recap")
        assert(flashed[#flashed] == "recap: nothing to summarize yet")

        current_session = nil
        run_command("/recap")
        assert(flashed[#flashed] == "recap: no focused session")

        current_session = "gone"
        run_command("/recap")
        assert(flashed[#flashed] == "recap: no such session")
    "#);
}

#[test]
fn recap_command_marks_the_session_checked() {
    run(r#"
        load_plugin()
        prompt_results = { "manual" }
        idle_session("s1")
        run_command("/recap")
        tick()
        assert(#items == 1, "the idle tick repeated the manual recap")
    "#);
}
