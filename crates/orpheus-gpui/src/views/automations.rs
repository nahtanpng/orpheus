//! Automations view matching `app/src/views/Automations.tsx`.

use std::time::Duration;

use gpui::{AnyElement, AsyncApp, Context, Entity, FontWeight, Window, div, img, prelude::*, px};
use orpheus_core::agent::AgentKind;
use orpheus_core::automations::{Automation, Run, RunStatus};
use orpheus_core::hub::Scheduled;

use crate::rpc;
use crate::state::AppModel;
use crate::state::board::{
    Schedule, base_name, describe_schedule, format_timestamp, kind_from_slug, kind_slug, parse_schedule,
    schedule_text,
};
use crate::state::View;
use crate::theme;
use crate::ui::dialog::dialog_scrim;
use crate::ui::primitives::{BtnKind, btn, opt_pill, toggle_switch};
use crate::ui::text_input::TextField;

fn outcome_label(s: RunStatus) -> &'static str {
    match s {
        RunStatus::Ran => "ran",
        RunStatus::SkippedPrecheck => "skipped: the precheck failed",
        RunStatus::SkippedRunning => "skipped: the previous run is still at work",
        RunStatus::SkippedLimit => "skipped: too many agents running",
        RunStatus::Failed => "failed",
    }
}

pub struct AutomationsView {
    model: Entity<AppModel>,
    list: Option<Vec<Scheduled>>,
    history: Option<(String, Vec<Run>)>,
    confirm_delete: Option<String>,
    editing: Option<Automation>,
    // Editor inputs
    ed_name: Entity<TextField>,
    ed_prompt: Entity<TextField>,
    ed_precheck: Entity<TextField>,
    ed_time: Entity<TextField>,
    ed_cron: Entity<TextField>,
    ed_every: String,
    ed_day: String,
    ed_project: String,
    ed_who: String,
    ed_worktree: bool,
    ed_saving: Option<bool>,
}

impl AutomationsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        let ed_name = cx.new(|cx| TextField::new("Daily code review", cx));
        let ed_prompt = cx.new(|cx| {
            TextField::new("Prompt for the agent…", cx)
                .multiline(true)
                .min_height(100.0)
        });
        let ed_precheck =
            cx.new(|cx| TextField::new("Optional command (skip when it fails)", cx).monospace(true));
        let ed_time = cx.new(|cx| TextField::new("09:00", cx).monospace(true));
        let ed_cron = cx.new(|cx| TextField::new("0 9 * * *", cx).monospace(true));

        let mut view = Self {
            model,
            list: None,
            history: None,
            confirm_delete: None,
            editing: None,
            ed_name,
            ed_prompt,
            ed_precheck,
            ed_time,
            ed_cron,
            ed_every: "daily".into(),
            ed_day: "mon".into(),
            ed_project: String::new(),
            ed_who: "claude".into(),
            ed_worktree: true,
            ed_saving: None,
        };
        view.load(cx);
        view.start_poll(cx);
        view
    }

    fn start_poll(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            loop {
                cx.background_executor().timer(Duration::from_secs(15)).await;
                let ok = this.update(cx, |this, cx| this.load(cx));
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::list_automations(&client) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(list) => {
                    this.list = Some(list);
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not list automations", e, cx));
                }
            });
        })
        .detach();
    }

    fn open_editor(&mut self, a: Automation, window: &mut Window, cx: &mut Context<Self>) {
        let sched = parse_schedule(&a.schedule);
        self.ed_name.update(cx, |tf, cx| tf.set_text(a.name.clone(), cx));
        self.ed_prompt.update(cx, |tf, cx| tf.set_text(a.prompt.clone(), cx));
        self.ed_precheck.update(cx, |tf, cx| {
            tf.set_text(a.precheck.clone().unwrap_or_default(), cx);
        });
        self.ed_time.update(cx, |tf, cx| tf.set_text(sched.time.clone(), cx));
        self.ed_cron.update(cx, |tf, cx| tf.set_text(sched.cron.clone(), cx));
        self.ed_every = sched.every;
        self.ed_day = sched.day;
        self.ed_project = if a.project.is_empty() {
            let st = self.model.read(cx);
            st.filter
                .clone()
                .or_else(|| st.projects.last().cloned())
                .unwrap_or_default()
        } else {
            a.project.clone()
        };
        self.ed_who = match (&a.bot, a.kind) {
            (Some(b), _) => format!("bot:{b}"),
            (None, Some(k)) => kind_slug(k).to_string(),
            (None, None) => kind_slug(self.model.read(cx).settings.default_agent).to_string(),
        };
        self.ed_worktree = a.worktree;
        self.ed_saving = a.saving;
        self.editing = Some(a);
        TextField::focus_entity(&self.ed_name, window, cx);
        cx.notify();
    }

    fn save_automation(&mut self, mut a: Automation, cx: &mut Context<Self>) {
        let client = self.model.read(cx).client.clone();
        a.since = crate::state::board::now_ms();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::save_automation(&client, &a) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(_) => {
                    this.editing = None;
                    this.load(cx);
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("The automation was not saved", e, cx));
                }
            });
        })
        .detach();
    }

    fn run_now(&mut self, id: String, cx: &mut Context<Self>) {
        let client = self.model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::run_automation(&client, &id) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(run) => {
                    let msg = if run.status == RunStatus::Ran {
                        "Automation started.".to_string()
                    } else {
                        format!("Not started: {}. {}", outcome_label(run.status), run.detail)
                    };
                    this.model.update(cx, |m, cx| m.toast(msg, None, false, cx));
                    this.load(cx);
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("The automation did not run", e, cx));
                }
            });
        })
        .detach();
    }

    fn toggle_history(&mut self, id: String, cx: &mut Context<Self>) {
        if self.history.as_ref().is_some_and(|(hid, _)| hid == &id) {
            self.history = None;
            cx.notify();
            return;
        }
        let client = self.model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::automation_runs(&client, &id).map(|runs| (id, runs)) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(h) = res {
                    this.history = Some(h);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for AutomationsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mono = theme::font_mono(cx);

        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .my(px(8.0))
            .mr(px(8.0))
            .bg(theme::s1())
            .border_1()
            .border_color(theme::line())
            .rounded(px(14.0))
            .overflow_hidden()
            .relative()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(60.0))
                    .px(px(20.0))
                    .border_b_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .flex_none()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Automations"),
                    )
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(12.0))
                            .text_color(theme::faint())
                            .child("prompts run on a schedule, in this computer's time"),
                    )
                    .child(div().flex_1())
                    .child(
                        btn("auto-new", BtnKind::White, false)
                            .child("New automation")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_editor(
                                    Automation {
                                        schedule: "daily 09:00".into(),
                                        worktree: true,
                                        enabled: true,
                                        ..Default::default()
                                    },
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .child(
                div()
                    .id("auto-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .when(self.list.as_ref().is_some_and(Vec::is_empty), |d| {
                        d.child(
                            div()
                                .py(px(60.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(10.0))
                                .child(img("sprites/filo.svg").w(px(46.0)).h(px(42.0)))
                                .child(
                                    div()
                                        .text_color(theme::faint())
                                        .child("No automations yet. They run while the daemon is up, even with the window closed."),
                                ),
                        )
                    })
                    .when_some(self.list.as_ref(), |d, list| {
                        d.children(list.iter().enumerate().map(|(ai, item)| {
                            let a = &item.automation;
                            let mut toggled = a.clone();
                            toggled.enabled = !a.enabled;
                            let a_edit = a.clone();
                            let id_run = a.id.clone();
                            let id_del = a.id.clone();
                            let id_hist = a.id.clone();
                            let is_confirm = self.confirm_delete.as_deref() == Some(a.id.as_str());
                            let runs = self
                                .history
                                .as_ref()
                                .filter(|(hid, _)| hid == &a.id)
                                .map(|(_, r)| r.clone());

                            div()
                                .max_w(px(820.0))
                                .p(px(14.0))
                                .rounded(px(12.0))
                                .bg(theme::s2())
                                .border_1()
                                .border_color(theme::line())
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            opt_pill(("a-en", ai), a.enabled)
                                                .h(px(28.0))
                                                .child(toggle_switch(a.enabled))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.save_automation(toggled.clone(), cx);
                                                })),
                                        )
                                        .child(
                                            div()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(a.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .font_family(mono.clone())
                                                .text_size(px(12.0))
                                                .text_color(theme::faint())
                                                .child(format!(
                                                    "{} · {}",
                                                    base_name(&a.project),
                                                    describe_schedule(&a.schedule)
                                                )),
                                        )
                                        .child(div().flex_1())
                                        .child(
                                            btn(("a-run", ai), BtnKind::Default, true)
                                                .child("Run now")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.run_now(id_run.clone(), cx);
                                                })),
                                        )
                                        .child(
                                            btn(("a-edit", ai), BtnKind::Ghost, true)
                                                .child("Edit")
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.open_editor(a_edit.clone(), window, cx);
                                                })),
                                        )
                                        .child(
                                            btn(("a-del", ai), BtnKind::Danger, true)
                                                .child(if is_confirm { "Delete it?" } else { "Delete" })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if is_confirm {
                                                        let client = this.model.read(cx).client.clone();
                                                        let del_id = id_del.clone();
                                                        this.confirm_delete = None;
                                                        cx.spawn(async move |this, cx: &mut AsyncApp| {
                                                            let _ = cx
                                                                .background_executor()
                                                                .spawn(async move {
                                                                    rpc::delete_automation(&client, &del_id)
                                                                })
                                                                .await;
                                                            let _ = this.update(cx, |this, cx| this.load(cx));
                                                        })
                                                        .detach();
                                                    } else {
                                                        this.confirm_delete = Some(id_del.clone());
                                                        cx.notify();
                                                    }
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(theme::muted())
                                        .child(a.prompt.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .font_family(mono.clone())
                                        .text_size(px(12.0))
                                        .text_color(theme::faint())
                                        .child(
                                            item.next_run_at
                                                .map_or_else(|| "off".into(), |t| format!("next {}", format_timestamp(t))),
                                        )
                                        .when_some(item.last_run.as_ref(), |d, lr| {
                                            d.child(format!(
                                                "· last {}, {}",
                                                format_timestamp(lr.at),
                                                outcome_label(lr.status)
                                            ))
                                        })
                                        .child(div().flex_1())
                                        .child(
                                            btn(("a-hist", ai), BtnKind::Ghost, true)
                                                .child("History")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.toggle_history(id_hist.clone(), cx);
                                                })),
                                        ),
                                )
                                .when_some(runs, |d, runs_list| {
                                    d.child(
                                        div()
                                            .pt(px(6.0))
                                            .border_t_1()
                                            .border_color(theme::line())
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.0))
                                            .when(runs_list.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .font_family(mono.clone())
                                                        .text_size(px(12.0))
                                                        .text_color(theme::faint())
                                                        .child("It has not run yet."),
                                                )
                                            })
                                            .children(runs_list.into_iter().enumerate().map(|(ri, r)| {
                                                let aid_opt = r.agent.clone();
                                                let m_open = self.model.clone();
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .text_size(px(12.0))
                                                    .child(
                                                        div()
                                                            .font_family(mono.clone())
                                                            .text_color(theme::faint())
                                                            .child(format_timestamp(r.at)),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .text_color(theme::muted())
                                                            .child(if r.detail.is_empty() {
                                                                outcome_label(r.status).to_string()
                                                            } else {
                                                                format!("{}: {}", outcome_label(r.status), r.detail)
                                                            }),
                                                    )
                                                    .when_some(aid_opt, |d, aid| {
                                                        d.child(
                                                            btn(("ar-open", ri), BtnKind::Ghost, true)
                                                                .child("Open")
                                                                .on_click(move |_, _, cx| {
                                                                    m_open.update(cx, |m, cx| {
                                                                        m.open(
                                                                            View::Agent {
                                                                                id: aid.clone(),
                                                                                initial_tab: None,
                                                                            },
                                                                            cx,
                                                                        );
                                                                    });
                                                                }),
                                                        )
                                                    })
                                            })),
                                    )
                                })
                        }))
                    }),
            )
            // Automation editor modal
            .when_some(self.editing.clone(), |d, base| {
                let close_weak = cx.entity().downgrade();
                let projects = self.model.read(cx).projects.clone();
                let bots = self.model.read(cx).bots.clone();
                let body: AnyElement = div()
                    .p(px(22.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if base.id.is_empty() {
                                "New automation"
                            } else {
                                "Edit automation"
                            }),
                    )
                    .child(self.ed_name.clone())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(projects.iter().enumerate().map(|(pi, p)| {
                                let pv = p.clone();
                                opt_pill(("aed-p", pi), self.ed_project == *p)
                                    .h(px(28.0))
                                    .child(base_name(p).to_string())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.ed_project = pv.clone();
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(["hourly", "daily", "weekdays", "weekly", "cron"].into_iter().enumerate().map(|(si, ev)| {
                                opt_pill(("aed-ev", si), self.ed_every == ev)
                                    .h(px(28.0))
                                    .child(ev)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.ed_every = ev.to_string();
                                        cx.notify();
                                    }))
                            })),
                    )
                    .when(
                        matches!(self.ed_every.as_str(), "daily" | "weekdays" | "weekly"),
                        |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .when(self.ed_every == "weekly", |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .gap(px(4.0))
                                                .children(["mon", "tue", "wed", "thu", "fri", "sat", "sun"].into_iter().enumerate().map(|(di, day)| {
                                                    opt_pill(("aed-day", di), self.ed_day == day)
                                                        .h(px(28.0))
                                                        .child(day)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.ed_day = day.to_string();
                                                            cx.notify();
                                                        }))
                                                })),
                                        )
                                    })
                                    .child(div().w(px(110.0)).child(self.ed_time.clone())),
                            )
                        },
                    )
                    .when(self.ed_every == "cron", |d| d.child(self.ed_cron.clone()))
                    .child(self.ed_prompt.clone())
                    .child(self.ed_precheck.clone())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.0))
                            .child(
                                opt_pill("aed-wt", self.ed_worktree)
                                    .child(toggle_switch(self.ed_worktree))
                                    .child("Worktree")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.ed_worktree = !this.ed_worktree;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                btn("aed-who", BtnKind::Default, true)
                                    .child(format!("Agent: {}", self.ed_who))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut choices = vec![
                                            "claude".to_string(),
                                            "codex".to_string(),
                                            "opencode".to_string(),
                                            "antigravity".to_string(),
                                        ];
                                        for b in &bots {
                                            choices.push(format!("bot:{}", b.name));
                                        }
                                        let idx = choices
                                            .iter()
                                            .position(|c| c == &this.ed_who)
                                            .unwrap_or(0);
                                        this.ed_who = choices[(idx + 1) % choices.len()].clone();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                btn("aed-cancel", BtnKind::Ghost, false)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.editing = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                btn("aed-save", BtnKind::White, false)
                                    .child("Save")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let sched = Schedule {
                                            every: this.ed_every.clone(),
                                            time: this.ed_time.read(cx).text().trim().to_string(),
                                            day: this.ed_day.clone(),
                                            cron: this.ed_cron.read(cx).text().trim().to_string(),
                                        };
                                        let pre = this.ed_precheck.read(cx).text().trim().to_string();
                                        let next = Automation {
                                            id: base.id.clone(),
                                            name: this.ed_name.read(cx).text().trim().to_string(),
                                            project: this.ed_project.clone(),
                                            prompt: this.ed_prompt.read(cx).text().trim().to_string(),
                                            kind: (!this.ed_who.starts_with("bot:"))
                                                .then(|| {
                                                    kind_from_slug(&this.ed_who)
                                                        .unwrap_or(AgentKind::Claude)
                                                }),
                                            bot: this.ed_who.strip_prefix("bot:").map(String::from),
                                            model: base.model.clone(),
                                            effort: base.effort.clone(),
                                            saving: this.ed_saving,
                                            schedule: schedule_text(&sched),
                                            precheck: (!pre.is_empty()).then_some(pre),
                                            worktree: this.ed_worktree,
                                            enabled: base.enabled,
                                            since: base.since,
                                            last_run_at: base.last_run_at,
                                        };
                                        this.save_automation(next, cx);
                                    })),
                            ),
                    )
                    .into_any_element();

                d.child(dialog_scrim(
                    "auto-ed-scrim",
                    640.0,
                    move |_, cx| {
                        let _ = close_weak.update(cx, |this, cx| {
                            this.editing = None;
                            cx.notify();
                        });
                    },
                    body,
                ))
            })
    }
}
