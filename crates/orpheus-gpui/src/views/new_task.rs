//! New task modal matching `app/src/views/NewTask.tsx`.

use std::sync::Mutex;

use gpui::{
    AnyElement, AsyncApp, Context, Entity, ExternalPaths, FontWeight, SharedString, Window, div,
    prelude::*, px,
};
use orpheus_core::agent::{AgentKind, IssueRef};
use orpheus_core::github::Issue;
use orpheus_core::hub::{Branches, CreateAgent, ProjectSetup, RaceRequest, Runner};

use crate::rpc;
use crate::state::board::{
    KINDS, base_name, insert_paths, kind_from_slug, kind_label, kind_slug, slugify,
};
use crate::state::models::{Family, efforts_for, model_name, model_rows};
use crate::state::task::{base_rows, proposed_branch};
use crate::state::{AppModel, View};
use crate::theme;
use crate::ui::dialog::dialog_scrim;
use crate::ui::primitives::{BtnKind, agent_icon, avatar, btn, kbd, opt_pill, toggle_switch};
use crate::ui::text_input::TextField;
use crate::views::welcome::pick_and_add_project;

#[derive(Clone, Default)]
struct SavedDraft {
    prompt: String,
    issue: Option<(String, IssueRef)>,
}

static DRAFT: Mutex<Option<SavedDraft>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskMode {
    One,
    Race,
    Coordinate,
}

#[derive(Debug, Clone)]
struct RunnerEntry {
    who: String,
    model: String,
    effort: String,
}

impl Default for RunnerEntry {
    fn default() -> Self {
        Self {
            who: "claude".into(),
            model: String::new(),
            effort: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubPopover {
    Project,
    Agent,
    Model(Option<usize>),
    Base,
    Issues,
}

pub struct NewTaskModal {
    model: Entity<AppModel>,
    project: String,
    who: String,
    mode: TaskMode,
    worktree: bool,
    base: Option<String>,
    model_choice: String,
    effort: String,
    branch_typed: Option<String>,
    saving: bool,
    auto_fix: bool,
    runners: Vec<RunnerEntry>,
    branches: Option<Branches>,
    setup: Option<ProjectSetup>,
    linked_issue: Option<(String, IssueRef)>,
    issues: Vec<Issue>,
    issues_loading: bool,
    popover: Option<SubPopover>,
    busy: bool,
    missing_prompt: bool,
    prompt_input: Entity<TextField>,
    branch_input: Entity<TextField>,
    issue_search: Entity<TextField>,
    model_search: Entity<TextField>,
}

impl NewTaskModal {
    pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let st = model.read(cx);
        let project = st
            .filter
            .clone()
            .or_else(|| st.projects.last().cloned())
            .unwrap_or_default();
        let who = kind_slug(st.settings.default_agent).to_string();
        let saving = st.settings.saving.enabled;
        let auto_fix = st.settings.auto_fix.enabled;

        let (draft_text, draft_issue) = DRAFT
            .lock()
            .unwrap()
            .clone()
            .map(|d| (d.prompt, d.issue))
            .unwrap_or_else(|| (String::new(), None));

        let prompt_input = cx.new(|cx| {
            TextField::new("Describe the task…", cx)
                .multiline(true)
                .borderless(true)
                .text_size(15.0)
                .min_height(96.0)
                .max_height(220.0)
                .with_text(draft_text)
                .on_change(|text, _, _| {
                    let mut guard = DRAFT.lock().unwrap();
                    let issue = guard.as_ref().and_then(|d| d.issue.clone());
                    *guard = Some(SavedDraft {
                        prompt: text.to_string(),
                        issue,
                    });
                })
        });

        let branch_input = cx.new(|cx| {
            TextField::new("branch-name", cx)
                .monospace(true)
                .text_size(13.0)
                .submit_on_enter(false)
        });
        let b_self = cx.entity().downgrade();
        cx.observe(&branch_input, move |this, input, cx| {
            let txt = input.read(cx).text().to_string();
            this.branch_typed = if txt.is_empty() { None } else { Some(txt) };
            let _ = &b_self;
            cx.notify();
        })
        .detach();

        let issue_search = cx.new(|cx| {
            TextField::new("Search GitHub issues…", cx)
                .text_size(13.0)
                .submit_on_enter(true)
        });

        let model_search = cx.new(|cx| {
            TextField::new("Filter models or type custom id…", cx)
                .text_size(13.0)
                .submit_on_enter(false)
        });

        TextField::focus_entity(&prompt_input, window, cx);

        let mut this = Self {
            model,
            project: project.clone(),
            who,
            mode: TaskMode::One,
            worktree: true,
            base: None,
            model_choice: String::new(),
            effort: String::new(),
            branch_typed: None,
            saving,
            auto_fix,
            runners: vec![RunnerEntry::default(), RunnerEntry::default()],
            branches: None,
            setup: None,
            linked_issue: draft_issue,
            issues: Vec::new(),
            issues_loading: false,
            popover: None,
            busy: false,
            missing_prompt: false,
            prompt_input,
            branch_input,
            issue_search,
            model_search,
        };
        if !project.is_empty() {
            this.load_project_meta(cx);
        }
        this
    }

    fn resolved_agent<'a>(&'a self, cx: &'a gpui::App) -> (AgentKind, Family, String) {
        let st = self.model.read(cx);
        if let Some(bot_name) = self.who.strip_prefix("bot:")
            && let Some(bot) = st.bots.iter().find(|b| b.name == bot_name)
        {
            let fam = Family::from_kind(bot.agent).unwrap_or(Family::Claude);
            return (bot.agent, fam, bot.name.clone());
        }
        let kind = kind_from_slug(&self.who).unwrap_or(AgentKind::Claude);
        let fam = Family::from_kind(kind).unwrap_or(Family::Claude);
        (kind, fam, kind_label(kind).to_string())
    }

    fn load_project_meta(&mut self, cx: &mut Context<Self>) {
        let project = self.project.clone();
        if project.is_empty() {
            return;
        }
        self.branches = None;
        self.setup = None;
        self.base = None;
        let client = self.model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let c1 = client.clone();
            let p1 = project.clone();
            let branches = cx
                .background_executor()
                .spawn(async move { rpc::list_branches(&c1, &p1).ok() })
                .await;
            let setup = cx
                .background_executor()
                .spawn(async move { rpc::project_setup(&client, &project).ok() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.branches = branches;
                this.setup = setup;
                cx.notify();
            });
        })
        .detach();
    }

    fn load_issues(&mut self, query: String, cx: &mut Context<Self>) {
        if self.project.is_empty() {
            return;
        }
        self.issues_loading = true;
        cx.notify();
        let client = self.model.read(cx).client.clone();
        let project = self.project.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::list_issues(&client, &project, &query) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.issues_loading = false;
                if let Ok(list) = res {
                    this.issues = list;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn attach_files(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files".into()),
        });
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let Some(files) = rx.await.ok().and_then(Result::ok).flatten() else {
                return;
            };
            let list: Vec<String> = files
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let _ = this.update(cx, |this, cx| {
                this.insert_file_paths(&list, cx);
            });
        })
        .detach();
    }

    fn insert_file_paths(&mut self, paths: &[String], cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.prompt_input.update(cx, |tf, cx| {
            let cur = tf.cursor_offset();
            let next = insert_paths(tf.text(), cur, paths);
            tf.set_text(next, cx);
        });
        self.missing_prompt = false;
        cx.notify();
    }

    fn trust_setup(&mut self, cx: &mut Context<Self>) {
        let Some(setup) = self.setup.clone() else {
            return;
        };
        let client = self.model.read(cx).client.clone();
        let project = self.project.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::trust_project(&client, &project, &setup.commands) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(()) => {
                    if let Some(s) = this.setup.as_mut() {
                        s.trusted = true;
                    }
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not trust project", e, cx));
                }
            });
        })
        .detach();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.project.is_empty() {
            return;
        }
        let (kind, _, _) = self.resolved_agent(cx);
        let shell = self.who == "shell";
        let racing = self.mode == TaskMode::Race;
        let coordinating = self.mode == TaskMode::Coordinate && !shell;
        let prompt = self.prompt_input.read(cx).text().trim().to_string();
        if prompt.is_empty() && !(shell && !racing) {
            self.missing_prompt = true;
            cx.notify();
            return;
        }

        let issue = self
            .linked_issue
            .as_ref()
            .filter(|(p, _)| p == &self.project)
            .map(|(_, r)| r.clone());
        let branch = self
            .branch_typed
            .as_ref()
            .map(|b| slugify(b))
            .filter(|_| !racing);

        self.busy = true;
        cx.notify();

        let client = self.model.read(cx).client.clone();
        let max_runners = if self.saving { 2 } else { 4 };
        let runners: Vec<Runner> = self
            .runners
            .iter()
            .take(max_runners)
            .map(|r| Runner {
                kind: (!r.who.starts_with("bot:"))
                    .then(|| kind_from_slug(&r.who).unwrap_or(AgentKind::Claude)),
                bot: r.who.strip_prefix("bot:").map(String::from),
                model: (!r.model.is_empty()).then(|| r.model.clone()),
                effort: (!r.effort.is_empty()).then(|| r.effort.clone()),
            })
            .collect();

        let project = self.project.clone();
        let base_branch = self.base.clone().filter(|b| !b.is_empty());
        let saving = Some(self.saving);

        if racing {
            let req = RaceRequest {
                project,
                prompt,
                base_branch,
                saving,
                runners,
                issue,
            };
            cx.spawn(async move |this, cx: &mut AsyncApp| {
                let res = cx
                    .background_executor()
                    .spawn(async move { rpc::create_race(&client, &req) })
                    .await;
                let _ = this.update(cx, |this, cx| match res {
                    Ok(agents) => {
                        *DRAFT.lock().unwrap() = None;
                        let race_id = agents
                            .first()
                            .and_then(|a| a.race.clone())
                            .unwrap_or_default();
                        this.model.update(cx, |m, cx| {
                            m.open(View::Race { id: race_id }, cx);
                        });
                    }
                    Err(e) => {
                        this.busy = false;
                        this.model
                            .update(cx, |m, cx| m.fail("Could not start race", e, cx));
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            let req = CreateAgent {
                project,
                kind: (!self.who.starts_with("bot:")).then_some(kind),
                bot: self.who.strip_prefix("bot:").map(String::from),
                prompt,
                model: (!self.model_choice.is_empty()).then(|| self.model_choice.clone()),
                effort: (!self.effort.is_empty()).then(|| self.effort.clone()),
                saving,
                worktree: self.worktree,
                branch,
                base_branch,
                cwd: None,
                race: None,
                coordinator: coordinating,
                parent: None,
                issue,
                automation: None,
                auto_fix: Some(!shell && self.worktree && self.auto_fix),
            };
            cx.spawn(async move |this, cx: &mut AsyncApp| {
                let res = cx
                    .background_executor()
                    .spawn(async move { rpc::create_agent(&client, &req) })
                    .await;
                let _ = this.update(cx, |this, cx| match res {
                    Ok(agent) => {
                        *DRAFT.lock().unwrap() = None;
                        this.model.update(cx, |m, cx| {
                            m.open(
                                View::Agent {
                                    id: agent.id,
                                    initial_tab: None,
                                },
                                cx,
                            );
                        });
                    }
                    Err(e) => {
                        this.busy = false;
                        this.model
                            .update(cx, |m, cx| m.fail("Could not create task", e, cx));
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }
}

impl Render for NewTaskModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.model.read(cx);
        let projects = st.projects.clone();
        let bots = st.bots.clone();
        let catalogs = st.catalogs.clone();
        let (kind, family, who_name) = self.resolved_agent(cx);
        let shell = self.who == "shell";
        let racing = self.mode == TaskMode::Race;
        let isolated = racing || self.worktree;
        let mono = theme::font_mono(cx);

        let prompt_txt = self.prompt_input.read(cx).text().to_string();
        let issue = self
            .linked_issue
            .as_ref()
            .filter(|(p, _)| p == &self.project)
            .map(|(_, r)| r.clone());
        let branch_hint = proposed_branch(&prompt_txt, issue.as_ref(), shell);
        let default_base = self
            .branches
            .as_ref()
            .and_then(|b| b.default.clone().or_else(|| b.current.clone()))
            .unwrap_or_else(|| "HEAD".into());
        let base_label = self
            .base
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_base)
            .to_string();

        let catalog = catalogs.get(&family);
        let model_label = if self.model_choice.is_empty() {
            "Default".to_string()
        } else {
            model_name(catalog, &self.model_choice)
        };
        let efforts = efforts_for(catalog, family, &self.model_choice);

        let m_close = self.model.clone();
        let max_runners = if self.saving { 2 } else { 4 };

        let body: AnyElement = div()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    if this.popover.is_some() {
                        this.popover = None;
                        cx.notify();
                    } else {
                        this.model.update(cx, |m, cx| {
                            m.modal = None;
                            cx.notify();
                        });
                    }
                    cx.stop_propagation();
                } else if ev.keystroke.key == "enter"
                    && (ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform)
                {
                    this.submit(cx);
                    cx.stop_propagation();
                }
            }))
            // Header bar: project + agent + mode
            .child(
                div()
                    .px(px(20.0))
                    .py(px(14.0))
                    .border_b_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        btn("nt-project", BtnKind::Default, true)
                            .child(if self.project.is_empty() {
                                "Choose project".to_string()
                            } else {
                                base_name(&self.project).to_string()
                            })
                            .child("▾")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.popover = (this.popover != Some(SubPopover::Project))
                                    .then_some(SubPopover::Project);
                                cx.notify();
                            })),
                    )
                    .when(!racing, |d| {
                        let bot_name = self.who.strip_prefix("bot:").map(str::to_string);
                        d.child(
                            btn("nt-agent", BtnKind::Default, true)
                                .child(if bot_name.is_some() {
                                    avatar(bot_name.as_deref(), 16.0)
                                } else {
                                    agent_icon(kind, 15.0)
                                })
                                .child(who_name.clone())
                                .child("▾")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.popover = (this.popover != Some(SubPopover::Agent))
                                        .then_some(SubPopover::Agent);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(4.0))
                            .children([
                                (TaskMode::One, "One"),
                                (TaskMode::Race, "Race"),
                                (TaskMode::Coordinate, "Coordinate"),
                            ]
                            .into_iter()
                            .map(|(m, lbl)| {
                                let idx: usize = match m {
                                    TaskMode::One => 0,
                                    TaskMode::Race => 1,
                                    TaskMode::Coordinate => 2,
                                };
                                opt_pill(("nt-mode", idx), self.mode == m)
                                    .h(px(28.0))
                                    .child(lbl)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.mode = m;
                                        cx.notify();
                                    }))
                            })),
                    ),
            )
            // Scrollable form body
            .child(
                div()
                    .id("nt-body")
                    .max_h(px(480.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(20.0))
                    // Prompt box (with file drop)
                    .child(
                        div()
                            .rounded(px(10.0))
                            .bg(theme::s2())
                            .border_1()
                            .border_color(if self.missing_prompt {
                                theme::del()
                            } else {
                                theme::line()
                            })
                            .p(px(12.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                                let list: Vec<String> = paths
                                    .paths()
                                    .iter()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .collect();
                                this.insert_file_paths(&list, cx);
                            }))
                            .child(self.prompt_input.clone())
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .when(!shell || racing, |d| {
                                        d.child(
                                            btn("nt-attach", BtnKind::Ghost, true)
                                                .child("Attach file")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.attach_files(cx);
                                                })),
                                        )
                                        .child(
                                            btn("nt-issue", BtnKind::Ghost, true)
                                                .child("From GitHub issue")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let open = this.popover != Some(SubPopover::Issues);
                                                    this.popover = open.then_some(SubPopover::Issues);
                                                    if open {
                                                        this.load_issues(String::new(), cx);
                                                    }
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .when_some(issue, |d, ir| {
                                        d.child(
                                            div()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded(px(6.0))
                                                .bg(theme::s3())
                                                .font_family(mono.clone())
                                                .text_size(px(12.0))
                                                .text_color(theme::muted())
                                                .child(format!("#{}", ir.number)),
                                        )
                                    }),
                            ),
                    )
                    // Race runners
                    .when(racing, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(theme::muted())
                                                .child(format!("Runners (2 to {max_runners})")),
                                        )
                                        .when(self.runners.len() < max_runners, |d| {
                                            d.child(
                                                btn("nt-add-runner", BtnKind::Default, true)
                                                    .child("+ Add runner")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.runners.push(RunnerEntry::default());
                                                        cx.notify();
                                                    })),
                                            )
                                        }),
                                )
                                .children(self.runners.iter().take(max_runners).enumerate().map(
                                    |(ri, r)| {
                                        let label = if let Some(b) = r.who.strip_prefix("bot:") {
                                            format!("bot:{b}")
                                        } else {
                                            r.who.clone()
                                        };
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                btn(("nt-runner-who", ri), BtnKind::Default, true)
                                                    .child(label)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        // Cycle through claude -> codex -> bots
                                                        let mut choices = vec![
                                                            "claude".to_string(),
                                                            "codex".to_string(),
                                                        ];
                                                        for b in &this.model.read(cx).bots {
                                                            choices.push(format!("bot:{}", b.name));
                                                        }
                                                        let pos = choices
                                                            .iter()
                                                            .position(|c| c == &this.runners[ri].who)
                                                            .unwrap_or(0);
                                                        this.runners[ri].who =
                                                            choices[(pos + 1) % choices.len()].clone();
                                                        this.runners[ri].model.clear();
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                btn(("nt-runner-mod", ri), BtnKind::Default, true)
                                                    .child(if r.model.is_empty() {
                                                        "Default model".to_string()
                                                    } else {
                                                        r.model.clone()
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        let fam = kind_from_slug(&this.runners[ri].who)
                                                            .and_then(Family::from_kind)
                                                            .unwrap_or(Family::Claude);
                                                        this.model.update(cx, |m, cx| {
                                                            m.load_models(fam, false, cx);
                                                        });
                                                        this.popover =
                                                            Some(SubPopover::Model(Some(ri)));
                                                        cx.notify();
                                                    })),
                                            )
                                            .when(self.runners.len() > 2, |d| {
                                                d.child(
                                                    btn(("nt-runner-rm", ri), BtnKind::Ghost, true)
                                                        .child("×")
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                if this.runners.len() > 2 {
                                                                    this.runners.remove(ri);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                            })
                                    },
                                )),
                        )
                    })
                    // Model & effort row (for One / Coordinate, non-shell)
                    .when(!racing && !shell, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(
                                    btn("nt-model", BtnKind::Default, true)
                                        .child(format!("Model: {model_label}"))
                                        .child("▾")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.model.update(cx, |m, cx| {
                                                m.load_models(family, false, cx);
                                            });
                                            this.popover = (this.popover
                                                != Some(SubPopover::Model(None)))
                                            .then_some(SubPopover::Model(None));
                                            cx.notify();
                                        })),
                                )
                                .children(efforts.into_iter().enumerate().map(|(ei, eff)| {
                                    let eff_val = eff.clone();
                                    opt_pill(("nt-eff", ei), self.effort == eff)
                                        .h(px(28.0))
                                        .child(eff)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.effort = if this.effort == eff_val {
                                                String::new()
                                            } else {
                                                eff_val.clone()
                                            };
                                            cx.notify();
                                        }))
                                })),
                        )
                    })
                    // Worktree + branch + base + toggles
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .gap(px(8.0))
                            .when(!racing, |d| {
                                d.child(
                                    opt_pill("nt-wt", self.worktree)
                                        .child(toggle_switch(self.worktree))
                                        .child("Worktree")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.worktree = !this.worktree;
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(isolated, |d| {
                                d.child(
                                    btn("nt-base", BtnKind::Default, true)
                                        .child(format!("From: {base_label}"))
                                        .child("▾")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.popover = (this.popover != Some(SubPopover::Base))
                                                .then_some(SubPopover::Base);
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(self.worktree && !racing, |d| {
                                d.child(
                                    div()
                                        .w(px(200.0))
                                        .child(self.branch_input.clone()),
                                )
                                .when(self.branch_typed.is_none(), |d| {
                                    d.child(
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(11.0))
                                            .text_color(theme::faint())
                                            .child(format!("→ {branch_hint}")),
                                    )
                                })
                            })
                            .child(
                                opt_pill("nt-saving", self.saving)
                                    .child(toggle_switch(self.saving))
                                    .child("Save tokens")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.saving = !this.saving;
                                        cx.notify();
                                    })),
                            )
                            .when(!racing && !shell && self.worktree, |d| {
                                d.child(
                                    opt_pill("nt-autofix", self.auto_fix)
                                        .child(toggle_switch(self.auto_fix))
                                        .child("Auto-fix CI")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.auto_fix = !this.auto_fix;
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    // `.orpheus.toml` trust warning
                    .when_some(self.setup.as_ref().filter(|s| !s.trusted), |d, setup| {
                        let summary = [
                            setup.commands.setup.as_deref().map(|s| format!("setup: {s}")),
                            setup.commands.archive.as_deref().map(|s| format!("archive: {s}")),
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · ");
                        d.child(
                            div()
                                .p(px(12.0))
                                .rounded(px(10.0))
                                .bg(theme::s2())
                                .border_1()
                                .border_color(theme::line2())
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(".orpheus.toml commands are not trusted yet"),
                                        )
                                        .when(!summary.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .font_family(mono.clone())
                                                    .text_size(px(12.0))
                                                    .text_color(theme::muted())
                                                    .child(summary),
                                            )
                                        }),
                                )
                                .child(
                                    btn("nt-trust", BtnKind::White, true)
                                        .child("Trust")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.trust_setup(cx);
                                        })),
                                ),
                        )
                    })
                    // Active inline popover (Project / Agent / Model / Base / Issues)
                    .when_some(self.popover, |d, pop| {
                        d.child(self.render_popover(pop, &projects, &bots, &catalogs, family, cx))
                    }),
            )
            // Footer
            .child(
                div()
                    .px(px(20.0))
                    .py(px(14.0))
                    .border_t_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        btn("nt-cancel", BtnKind::Ghost, false)
                            .child("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.update(cx, |m, cx| {
                                    m.modal = None;
                                    cx.notify();
                                });
                            })),
                    )
                    .child(
                        btn("nt-submit", BtnKind::White, false)
                            .child(if self.busy {
                                "Starting…"
                            } else if racing {
                                "Start race"
                            } else {
                                "Start task"
                            })
                            .child(kbd("Ctrl Enter", true))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.submit(cx);
                            })),
                    ),
            )
            .into_any_element();

        dialog_scrim(
            "new-task-scrim",
            680.0,
            move |_, cx| {
                m_close.update(cx, |m, cx| {
                    m.modal = None;
                    cx.notify();
                });
            },
            body,
        )
    }
}

impl NewTaskModal {
    fn render_popover(
        &self,
        pop: SubPopover,
        projects: &[String],
        bots: &[orpheus_core::bots::Bot],
        catalogs: &std::collections::HashMap<Family, orpheus_core::models::Catalog>,
        family: Family,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mono = theme::font_mono(cx);
        let box_base = div()
            .p(px(10.0))
            .rounded(px(10.0))
            .bg(theme::s2())
            .border_1()
            .border_color(theme::line2())
            .flex()
            .flex_col()
            .gap(px(6.0))
            .max_h(px(220.0))
            .id("nt-popover")
            .overflow_y_scroll();

        match pop {
            SubPopover::Project => {
                let m_add = self.model.clone();
                box_base
                    .children(projects.iter().enumerate().map(|(i, p)| {
                        let p_val = p.clone();
                        btn(("nt-pop-proj", i), BtnKind::Ghost, true)
                            .w_full()
                            .justify_between()
                            .child(base_name(p).to_string())
                            .child(
                                div()
                                    .font_family(mono.clone())
                                    .text_size(px(11.0))
                                    .text_color(theme::faint())
                                    .child(p.clone()),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.project = p_val.clone();
                                this.popover = None;
                                this.load_project_meta(cx);
                                cx.notify();
                            }))
                    }))
                    .child(
                        btn("nt-pop-add-proj", BtnKind::Default, true)
                            .w_full()
                            .child("+ Add project folder")
                            .on_click(move |_, _, cx| {
                                pick_and_add_project(m_add.clone(), cx);
                            }),
                    )
                    .into_any_element()
            }
            SubPopover::Agent => box_base
                .children(KINDS.iter().enumerate().map(|(i, (k, lbl))| {
                    let slug = kind_slug(*k).to_string();
                    btn(("nt-pop-kind", i), BtnKind::Ghost, true)
                        .w_full()
                        .child(agent_icon(*k, 16.0))
                        .child(*lbl)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.who = slug.clone();
                            this.model_choice.clear();
                            this.effort.clear();
                            this.popover = None;
                            cx.notify();
                        }))
                }))
                .children(bots.iter().enumerate().map(|(i, b)| {
                    let who = format!("bot:{}", b.name);
                    let role = b.role.clone();
                    btn(("nt-pop-bot", i), BtnKind::Ghost, true)
                        .w_full()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(avatar(b.avatar.as_deref().or(Some(&b.name)), 16.0))
                                .child(b.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme::faint())
                                .child(role),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.who = who.clone();
                            this.model_choice.clear();
                            this.effort.clear();
                            this.popover = None;
                            cx.notify();
                        }))
                }))
                .into_any_element(),
            SubPopover::Model(runner_idx) => {
                let target_fam = match runner_idx {
                    Some(ri) => kind_from_slug(&self.runners[ri].who)
                        .and_then(Family::from_kind)
                        .unwrap_or(Family::Claude),
                    None => family,
                };
                let cat = catalogs.get(&target_fam);
                let query = self.model_search.read(cx).text().to_string();
                let current = match runner_idx {
                    Some(ri) => &self.runners[ri].model,
                    None => &self.model_choice,
                };
                let rows = model_rows(cat, &query, current, "CLI default");
                box_base
                    .child(self.model_search.clone())
                    .children(rows.top.into_iter().chain(rows.folded).enumerate().map(|(i, r)| {
                        let val = r.value.clone();
                        let hint_label = if r.custom { "custom".to_string() } else { r.hint };
                        btn(("nt-pop-mod", i), BtnKind::Ghost, true)
                            .w_full()
                            .justify_between()
                            .child(r.name)
                            .child(
                                div()
                                    .font_family(mono.clone())
                                    .text_size(px(11.0))
                                    .text_color(theme::faint())
                                    .child(hint_label),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match runner_idx {
                                    Some(ri) => this.runners[ri].model = val.clone(),
                                    None => this.model_choice = val.clone(),
                                }
                                this.popover = None;
                                cx.notify();
                            }))
                    }))
                    .when_some(rows.custom, |d, custom_val| {
                        let cv = custom_val.clone();
                        d.child(
                            btn("nt-pop-mod-custom", BtnKind::Default, true)
                                .w_full()
                                .child(format!("Use custom model \"{custom_val}\""))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match runner_idx {
                                        Some(ri) => this.runners[ri].model = cv.clone(),
                                        None => this.model_choice = cv.clone(),
                                    }
                                    this.popover = None;
                                    cx.notify();
                                })),
                        )
                    })
                    .into_any_element()
            }
            SubPopover::Base => {
                let Some(branches) = self.branches.as_ref() else {
                    return box_base
                        .child(div().text_color(theme::faint()).child("Loading branches…"))
                        .into_any_element();
                };
                let rows = base_rows(branches, "", self.base.as_deref().unwrap_or(""));
                box_base
                    .child(
                        btn("nt-pop-base-cur", BtnKind::Ghost, true)
                            .w_full()
                            .child("Default / current HEAD")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.base = None;
                                this.popover = None;
                                cx.notify();
                            })),
                    )
                    .children(rows.top.into_iter().chain(rows.older).enumerate().map(|(i, r)| {
                        let name = r.name.clone();
                        btn(("nt-pop-base", i), BtnKind::Ghost, true)
                            .w_full()
                            .justify_between()
                            .child(SharedString::from(r.name))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme::faint())
                                    .child(r.note),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.base = Some(name.clone());
                                this.popover = None;
                                cx.notify();
                            }))
                    }))
                    .into_any_element()
            }
            SubPopover::Issues => box_base
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.0))
                        .child(div().flex_1().child(self.issue_search.clone()))
                        .child(
                            btn("nt-pop-iss-go", BtnKind::Default, true)
                                .child("Search")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let q = this.issue_search.read(cx).text().to_string();
                                    this.load_issues(q, cx);
                                })),
                        ),
                )
                .when(self.issues_loading, |d| {
                    d.child(div().text_color(theme::faint()).child("Loading issues…"))
                })
                .children(self.issues.iter().enumerate().map(|(i, iss)| {
                    let iss_clone = iss.clone();
                    btn(("nt-pop-iss", i), BtnKind::Ghost, true)
                        .w_full()
                        .justify_between()
                        .child(format!("#{} {}", iss.number, iss.title))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let body = [
                                format!("#{} {}", iss_clone.number, iss_clone.title),
                                iss_clone.body.trim().to_string(),
                                iss_clone.url.clone(),
                            ]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                            this.prompt_input.update(cx, |tf, cx| tf.set_text(body, cx));
                            this.worktree = true;
                            this.linked_issue = Some((
                                this.project.clone(),
                                IssueRef {
                                    number: iss_clone.number,
                                    url: iss_clone.url.clone(),
                                },
                            ));
                            this.popover = None;
                            this.missing_prompt = false;
                            cx.notify();
                        }))
                }))
                .into_any_element(),
        }
    }
}
