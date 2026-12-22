//! Everything a client can ask the daemon for, by name.

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::hub::Hub;

fn arg<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T> {
    serde_json::from_value(params.get(name).cloned().unwrap_or(Value::Null))
        .with_context(|| format!("invalid parameter: {name}"))
}

fn reply(value: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

pub fn dispatch(hub: &Arc<Hub>, method: &str, p: &Value) -> Result<Value> {
    let id = || arg::<String>(p, "id");
    match method {
        "check_tools" => reply(hub.check_tools()),
        "list_projects" => reply(hub.projects()?),
        "add_project" => reply(hub.add_project(&arg::<String>(p, "path")?)?),
        "remove_project" => {
            hub.remove_project(&arg::<String>(p, "path")?)?;
            reply(())
        }
        "project_setup" => reply(hub.project_setup(&arg::<String>(p, "project")?)?),
        "trust_project" => {
            reply(hub.trust_project(&arg::<String>(p, "project")?, &arg(p, "commands")?)?)
        }
        "list_branches" => reply(hub.branches(&arg::<String>(p, "project")?)),
        "list_models" => reply(hub.models(arg(p, "agent")?, arg(p, "refresh")?)),
        "list_agents" => reply(hub.agents()),
        "create_agent" => reply(hub.create_agent(arg(p, "request")?)?),
        "create_race" => reply(hub.create_race(arg(p, "request")?)?),
        "pick_race" => reply(hub.pick_race(&id()?)?),
        "kill_agent" => {
            hub.kill_agent(&id()?);
            reply(())
        }
        "archive_agent" => {
            reply(hub.archive_agent(&id()?, arg(p, "remove_worktree")?, arg(p, "force")?)?)
        }
        "unarchive_agent" => reply(hub.unarchive_agent(&id()?)?),
        "list_terminals" => reply(hub.terminals()),
        "open_terminal" => reply(hub.open_terminal(&arg::<String>(p, "project")?)?),
        "close_terminal" => {
            hub.close_terminal(&id()?);
            reply(())
        }
        "get_settings" => reply(hub.settings()),
        "save_settings" => reply(hub.save_settings(arg(p, "settings")?)?),
        "resume_agent" => reply(hub.resume_agent(&id()?)?),
        "list_archived" => reply(hub.archived()?),
        "uncommitted" => reply(hub.uncommitted(&id()?)?),
        "answer" => reply(hub.answer(&id()?, arg(p, "answer")?)?),
        "instruct" => reply(hub.instruct(&id()?, &arg::<String>(p, "message")?)?),
        "pause" => reply(hub.pause(&id()?)?),
        "list_automations" => reply(hub.automations()?),
        "automation_runs" => reply(hub.automation_runs(&id()?)?),
        "save_automation" => reply(hub.save_automation(arg(p, "automation")?)?),
        "delete_automation" => reply(hub.delete_automation(&id()?)?),
        "run_automation" => reply(hub.run_automation(&id()?)?),
        "list_issues" => {
            reply(hub.issues(&arg::<String>(p, "project")?, &arg::<String>(p, "search")?)?)
        }
        "set_auto_fix" => reply(hub.set_auto_fix(&id()?, arg(p, "on")?)?),
        "pr_status" => reply(hub.pr_status(&id()?)?),
        "send_pr_feedback" => reply(hub.send_pr_feedback(&id()?, &arg::<Vec<String>>(p, "keys")?)?),
        "merge_plan" => reply(hub.merge_plan(&id()?)?),
        "pr_draft" => reply(hub.pr_draft(&id()?)?),
        "create_pr" => reply(hub.create_pr(
            &id()?,
            &arg::<String>(p, "title")?,
            &arg::<String>(p, "body")?,
            arg(p, "draft")?,
        )?),
        "merge" => reply(hub.merge(
            &id()?,
            arg(p, "pr")?,
            &arg::<String>(p, "head")?,
            arg(p, "method")?,
        )?),
        "save_bot" => reply(hub.save_bot(&arg(p, "spec")?, arg(p, "create")?)?),
        "save_bot_doc" => reply(hub.save_bot_doc(
            &arg::<String>(p, "name")?,
            &arg::<String>(p, "file")?,
            &arg::<String>(p, "content")?,
        )?),
        "remove_bot" => reply(hub.remove_bot(&arg::<String>(p, "name")?)?),
        "mark_seen" => {
            hub.mark_seen(&id()?);
            reply(())
        }
        "pty_input" => reply(hub.input(&id()?, &arg::<String>(p, "data")?)?),
        "pty_resize" => reply(hub.resize(&id()?, arg(p, "cols")?, arg(p, "rows")?)?),
        "diff_stats" => reply(hub.diff_stats(&id()?)?),
        "diff_patch" => reply(hub.diff_patch(&id()?)?),
        "chat" => {
            let subagent: Option<String> = arg(p, "subagent")?;
            reply(hub.chat(&id()?, arg(p, "after")?, subagent.as_deref())?)
        }
        "ai_info" => reply(hub.ai_info(&id()?)?),
        "spend_report" => {
            let since: Option<String> = arg(p, "since")?;
            reply(hub.spend_report(since.as_deref(), arg(p, "saving")?)?)
        }
        "usage" => reply(hub.usage()),
        "price_table" => reply(crate::prices::built_in()),
        "list_bots" => reply(hub.bots()),
        "list_messages" => reply(hub.messages()?),
        _ => bail!("unknown method: {method}"),
    }
}
