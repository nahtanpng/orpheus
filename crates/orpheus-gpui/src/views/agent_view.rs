//! Agent workspace view: header, Chat | Terminal switch, AgentQuestion,
//! resizable AgentPanel (Info, Diff with line comments, PR), and PR/Merge/Archive dialogs.

use std::collections::HashSet;

use gpui::{
    AnyElement, AsyncApp, Context, Entity, FontWeight, KeyDownEvent, MouseButton, MouseMoveEvent,
    MouseUpEvent, Window, div, prelude::*, px,
};
use orpheus_core::agent::{Agent, AgentKind, AgentState};
use orpheus_core::git_diff::FileStat;
use orpheus_core::github::{Outcome as CheckOutcome, PrStatus};
use orpheus_core::merge::{Blocker, MergePlan, Method};
use orpheus_core::question::{Answer, QuestionKind};

use crate::daemon_client;
use crate::rpc::{self, AgentInfo};
use crate::state::AppModel;
use crate::state::board::{
    ColumnId, DiffComment, DiffLineKind, base_name, breakdown, can_resume, column_of,
    compact_number, elapsed, estimate, format_review, format_timestamp, kind_slug, parse_patch,
    state_name, total_tokens,
};
use crate::state::chat::AgentMode;
use crate::state::panel::{PanelTab, resized_width, tabs_of};
use crate::state::shortcuts::{Action, combo_for};
use crate::state::View;
use crate::terminal::TerminalView;
use crate::theme;
use crate::ui::dialog::dialog_scrim;
use crate::ui::primitives::{BtnKind, avatar, btn, dot, kbd, opt_pill, toggle_switch};
use crate::ui::text_input::TextField;
use crate::views::board::send_answer;
use crate::views::chat_view::ChatView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentDialog {
    PullRequest,
    Merge,
    Archive { uncommitted: u64 },
}

pub struct AgentView {
    pub agent_id: String,
    model: Entity<AppModel>,
    terminal: Entity<TerminalView>,
    chat: Option<Entity<ChatView>>,
    mode: AgentMode,
    panel_open: bool,
    panel_tab: PanelTab,
    panel_expanded: bool,
    panel_width: f32,
    dragging_divider: Option<(f32, f32)>,
    // Question free-text note
    note_open: bool,
    note_input: Entity<TextField>,
    // Info tab
    ai_info: Option<AgentInfo>,
    ai_info_stamp: Option<(String, Option<String>)>,
    // Diff tab
    diff_files: Option<Vec<FileStat>>,
    diff_patch: String,
    diff_stamp: (u32, u32),
    selected_file: Option<String>,
    file_list_open: bool,
    comment_editing: Option<(String, u64, bool, String)>,
    comment_input: Entity<TextField>,
    // PR tab
    pr_status: Option<Option<PrStatus>>,
    pr_error: Option<String>,
    pr_picked: HashSet<String>,
    pr_url_override: Option<String>,
    pr_busy: bool,
    // Dialogs
    dialog: Option<AgentDialog>,
    pr_title_input: Entity<TextField>,
    pr_body_input: Entity<TextField>,
    pr_base: String,
    pr_draft_flag: bool,
    pr_creating: bool,
    merge_plan: Option<MergePlan>,
    merge_error: Option<String>,
    merge_method: Method,
    merge_cleanup: bool,
    merge_busy: bool,
}

impl AgentView {
    pub fn new(
        agent_id: String,
        initial_tab: Option<PanelTab>,
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let st = model.read(cx);
        let client = st.client.clone();
        let data_dir = st.data_dir.clone();
        let agent = st.agents.get(&agent_id).cloned();
        let is_claude = agent.as_ref().is_some_and(|a| {
            matches!(a.kind, AgentKind::Claude | AgentKind::OpenCode | AgentKind::Antigravity)
        });
        let agent_keys = agent.as_ref().is_some_and(|a| a.kind != AgentKind::Shell);
        let panel_tab = initial_tab.unwrap_or(PanelTab::Info);
        let panel_open = initial_tab.is_some() || st.prefs.panel_open;
        let panel_width = st.prefs.width_for(panel_tab);
        let mode = if is_claude {
            st.prefs.mode()
        } else {
            AgentMode::Terminal
        };

        let terminal = cx.new(|cx| {
            TerminalView::new(agent_id.clone(), client, data_dir, agent_keys, cx)
        });

        let chat = if is_claude {
            let self_weak_term = cx.entity().downgrade();
            Some(cx.new(|cx| {
                ChatView::new(
                    agent_id.clone(),
                    model.clone(),
                    move |_, cx| {
                        let _ = self_weak_term.update(cx, |this, cx| {
                            this.set_mode(AgentMode::Terminal, cx);
                        });
                    },
                    cx,
                )
            }))
        } else {
            None
        };

        let note_input = cx.new(|cx| {
            TextField::new("Reason or answer…", cx)
                .text_size(13.0)
                .submit_on_enter(true)
        });
        let comment_input = cx.new(|cx| {
            TextField::new("Comment on this line…", cx)
                .multiline(true)
                .text_size(13.0)
                .min_height(52.0)
        });
        let pr_title_input = cx.new(|cx| TextField::new("PR title", cx).text_size(14.0));
        let pr_body_input = cx.new(|cx| {
            TextField::new("Description", cx)
                .multiline(true)
                .monospace(true)
                .text_size(13.0)
                .min_height(160.0)
        });

        if mode == AgentMode::Terminal {
            TerminalView::focus_entity(&terminal, window, cx);
        }

        let mut view = Self {
            agent_id,
            model,
            terminal,
            chat,
            mode,
            panel_open,
            panel_tab,
            panel_expanded: false,
            panel_width,
            dragging_divider: None,
            note_open: false,
            note_input,
            ai_info: None,
            ai_info_stamp: None,
            diff_files: None,
            diff_patch: String::new(),
            diff_stamp: (u32::MAX, u32::MAX),
            selected_file: None,
            file_list_open: true,
            comment_editing: None,
            comment_input,
            pr_status: None,
            pr_error: None,
            pr_picked: HashSet::new(),
            pr_url_override: None,
            pr_busy: false,
            dialog: None,
            pr_title_input,
            pr_body_input,
            pr_base: String::new(),
            pr_draft_flag: false,
            pr_creating: false,
            merge_plan: None,
            merge_error: None,
            merge_method: Method::Squash,
            merge_cleanup: true,
            merge_busy: false,
        };
        view.ensure_tab_loaded(cx);
        view
    }

    fn set_mode(&mut self, next: AgentMode, cx: &mut Context<Self>) {
        self.mode = next;
        self.model.update(cx, |m, _| {
            m.prefs.set_mode(next);
            m.prefs.save(&m.data_dir);
        });
        cx.notify();
    }

    fn ensure_tab_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.model.read(cx).agents.get(&self.agent_id).cloned() else {
            return;
        };
        match self.panel_tab {
            PanelTab::Info => {
                let stamp = (agent.id.clone(), agent.model.clone());
                if self.ai_info_stamp.as_ref() != Some(&stamp) {
                    self.ai_info_stamp = Some(stamp);
                    self.load_ai_info(cx);
                }
            }
            PanelTab::Diff => {
                let stamp = (agent.added, agent.removed);
                if self.diff_stamp != stamp || self.diff_files.is_none() {
                    self.diff_stamp = stamp;
                    self.load_diff(cx);
                }
            }
            PanelTab::Pr => {
                if self.pr_status.is_none() && self.pr_error.is_none() {
                    self.load_pr_status(cx);
                }
            }
        }
    }

    fn load_ai_info(&self, cx: &mut Context<Self>) {
        let client = self.model.read(cx).client.clone();
        let id = self.agent_id.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::ai_info(&client, &id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(info) = res {
                    this.ai_info = Some(info);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn load_diff(&self, cx: &mut Context<Self>) {
        let client = self.model.read(cx).client.clone();
        let id = self.agent_id.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let files = rpc::diff_stats(&client, &id)?;
                    let patch = rpc::diff_patch(&client, &id)?;
                    Ok::<_, anyhow::Error>((files, patch))
                })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok((files, patch)) => {
                    this.diff_files = Some(files);
                    this.diff_patch = patch;
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not read the diff", e, cx));
                }
            });
        })
        .detach();
    }

    fn load_pr_status(&mut self, cx: &mut Context<Self>) {
        self.pr_status = None;
        self.pr_error = None;
        let client = self.model.read(cx).client.clone();
        let id = self.agent_id.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::pr_status(&client, &id) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(status) => {
                    this.pr_picked.clear();
                    if let Some(pr) = &status {
                        this.pr_url_override = Some(pr.url.clone());
                        for c in &pr.checks {
                            if c.outcome == CheckOutcome::Failed && !c.sent {
                                this.pr_picked.insert(c.key.clone());
                            }
                        }
                        for c in &pr.comments {
                            if c.trusted && !c.sent {
                                this.pr_picked.insert(c.key.clone());
                            }
                        }
                    }
                    this.pr_status = Some(status);
                    cx.notify();
                }
                Err(e) => {
                    this.pr_error = Some(format!("{e:#}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn open_pr_dialog(&mut self, agent: &Agent, cx: &mut Context<Self>) {
        let title = agent.title.clone();
        let base = agent.base_branch.clone().unwrap_or_default();
        self.pr_title_input.update(cx, |tf, cx| tf.set_text(title, cx));
        self.pr_body_input.update(cx, |tf, cx| tf.set_text("", cx));
        self.pr_base = base;
        self.pr_draft_flag = false;
        self.pr_creating = false;
        self.dialog = Some(AgentDialog::PullRequest);
        cx.notify();

        let client = self.model.read(cx).client.clone();
        let id = agent.id.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::pr_draft(&client, &id) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(draft) => {
                    this.pr_body_input
                        .update(cx, |tf, cx| tf.set_text(draft.body, cx));
                    this.pr_base = draft.base;
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not prepare PR draft", e, cx));
                }
            });
        })
        .detach();
    }

    fn open_merge_dialog(&mut self, cx: &mut Context<Self>) {
        self.merge_plan = None;
        self.merge_error = None;
        self.merge_busy = false;
        self.dialog = Some(AgentDialog::Merge);
        cx.notify();

        let client = self.model.read(cx).client.clone();
        let id = self.agent_id.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::merge_plan(&client, &id) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(plan) => {
                    this.merge_plan = Some(plan);
                    cx.notify();
                }
                Err(e) => {
                    this.merge_error = Some(format!("{e:#}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn ask_archive(&mut self, agent: &Agent, cx: &mut Context<Self>) {
        if agent.worktree.is_none() {
            self.run_archive(false, false, cx);
            return;
        }
        let client = self.model.read(cx).client.clone();
        let id = agent.id.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let count = cx
                .background_executor()
                .spawn(async move { rpc::uncommitted(&client, &id).unwrap_or(0) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = Some(AgentDialog::Archive { uncommitted: count });
                cx.notify();
            });
        })
        .detach();
    }

    fn run_archive(&mut self, remove_wt: bool, force: bool, cx: &mut Context<Self>) {
        let client = self.model.read(cx).client.clone();
        let id = self.agent_id.clone();
        self.dialog = None;
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::archive_agent(&client, &id, remove_wt, force) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(()) => {
                    this.model.update(cx, |m, cx| {
                        m.toast("Task archived.", None, false, cx);
                        m.open(View::Board, cx);
                    });
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not archive task", e, cx));
                }
            });
        })
        .detach();
    }

    fn request_changes(&mut self, cx: &mut Context<Self>) {
        let comments = self
            .model
            .read(cx)
            .reviews
            .get(&self.agent_id)
            .cloned()
            .unwrap_or_default();
        if comments.is_empty() {
            return;
        }
        let msg = format_review(&comments);
        let client = self.model.read(cx).client.clone();
        let id = self.agent_id.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::instruct(&client, &id, &msg) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(()) => {
                    let aid = this.agent_id.clone();
                    this.model.update(cx, |m, cx| {
                        m.reviews.remove(&aid);
                        m.toast("Review comments sent to the agent.", None, false, cx);
                    });
                    this.panel_expanded = false;
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not send review comments", e, cx));
                }
            });
        })
        .detach();
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "escape" && self.panel_expanded {
            self.panel_expanded = false;
            cx.notify();
            cx.stop_propagation();
        }
    }
}

impl Render for AgentView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(agent) = self.model.read(cx).agents.get(&self.agent_id).cloned() else {
            let m_back = self.model.clone();
            return div()
                .flex_1()
                .size_full()
                .my(px(8.0))
                .mr(px(8.0))
                .bg(theme::s1())
                .border_1()
                .border_color(theme::line())
                .rounded(px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child("This agent is no longer here.")
                .child(
                    btn("av-missing-back", BtnKind::Default, false)
                        .child("Back to board")
                        .on_click(move |_, _, cx| {
                            m_back.update(cx, |m, cx| m.open(View::Board, cx));
                        }),
                )
                .into_any_element();
        };

        self.ensure_tab_loaded(cx);

        let col = column_of(agent.state);
        let is_claude = matches!(
            agent.kind,
            AgentKind::Claude | AgentKind::OpenCode | AgentKind::Antigravity
        );
        let mode = if is_claude {
            self.mode
        } else {
            AgentMode::Terminal
        };
        let tabs = tabs_of(&agent);
        if !tabs.contains(&self.panel_tab) {
            self.panel_tab = PanelTab::Info;
        }
        let now = crate::state::board::now_ms();
        let mono = theme::font_mono(cx);
        let who = agent
            .bot
            .clone()
            .unwrap_or_else(|| kind_slug(agent.kind).to_string());
        let panel_kbd = combo_for(Action::TogglePanel, &self.model.read(cx).settings.shortcuts);
        let m_back = self.model.clone();
        let m_pause = self.model.clone();
        let aid_pause = agent.id.clone();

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
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                if let Some((start_x, start_w)) = this.dragging_divider {
                    let room = f32::from(window.viewport_size().width) - 250.0;
                    let w = resized_width(start_w, start_x, f32::from(ev.position.x), room);
                    this.panel_width = w;
                    let tab = this.panel_tab;
                    this.model.update(cx, |m, _| {
                        m.prefs.set_width(tab, w);
                        m.prefs.save(&m.data_dir);
                    });
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| {
                this.dragging_divider = None;
            }))
            // Header
            .child(
                div()
                    .h(px(60.0))
                    .px(px(16.0))
                    .border_b_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .flex_none()
                    .child(
                        btn("av-back", BtnKind::Default, true)
                            .child("←")
                            .on_click(move |_, _, cx| {
                                m_back.update(cx, |m, cx| m.open(View::Board, cx));
                            }),
                    )
                    .child(avatar(agent.bot.as_deref(), 26.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(15.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(if agent.title.is_empty() {
                                                "untitled".to_string()
                                            } else {
                                                agent.title.clone()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .px(px(7.0))
                                            .py(px(1.0))
                                            .rounded(px(99.0))
                                            .bg(match col {
                                                ColumnId::Turn => theme::turn_soft(),
                                                ColumnId::Done => theme::done_soft(),
                                                _ => theme::s3(),
                                            })
                                            .text_size(px(11.0))
                                            .text_color(match col {
                                                ColumnId::Turn => theme::turn(),
                                                ColumnId::Done => theme::done(),
                                                ColumnId::Working => theme::text(),
                                                ColumnId::Idle => theme::muted(),
                                            })
                                            .child(state_name(col)),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(mono.clone())
                                    .text_size(px(12.0))
                                    .text_color(theme::faint())
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(format!(
                                        "{who} · {} · {} · {}",
                                        base_name(&agent.project),
                                        agent.branch.as_deref().unwrap_or("no git"),
                                        elapsed(agent.state_since, now),
                                    )),
                            ),
                    )
                    // Chat | Terminal switcher
                    .when(is_claude, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(4.0))
                                .child(
                                    opt_pill("av-mode-chat", mode == AgentMode::Chat)
                                        .h(px(28.0))
                                        .child("Chat")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_mode(AgentMode::Chat, cx);
                                        })),
                                )
                                .child(
                                    opt_pill("av-mode-term", mode == AgentMode::Terminal)
                                        .h(px(28.0))
                                        .child("Terminal")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.set_mode(AgentMode::Terminal, cx);
                                            TerminalView::focus_entity(&this.terminal, window, cx);
                                        })),
                                ),
                        )
                    })
                    // Open in external editor / browser code-server
                    .child(
                        btn("av-editor", BtnKind::Default, true)
                            .child("Open in editor")
                            .on_click(cx.listener({
                                let cwd = agent.cwd.clone();
                                move |this, _, _, cx| {
                                    let cfg = this
                                        .model
                                        .read(cx)
                                        .settings
                                        .editor
                                        .open_command
                                        .clone();
                                    if let Err(e) =
                                        daemon_client::open_in_editor(&cwd, cfg.as_deref(), None)
                                    {
                                        this.model.update(cx, |m, cx| {
                                            m.fail("Could not open editor", e, cx);
                                        });
                                    }
                                }
                            })),
                    )
                    .child(
                        btn("av-code-web", BtnKind::Ghost, true)
                            .child("VS Code Web")
                            .on_click(cx.listener({
                                let cwd = agent.cwd.clone();
                                move |this, _, _, cx| {
                                    let st = this.model.read(cx);
                                    let data_dir = st.data_dir.clone();
                                    let srv = st.settings.editor.server_path.clone();
                                    if let Err(e) = daemon_client::open_code_server_in_browser(
                                        &data_dir,
                                        &cwd,
                                        srv.as_deref(),
                                    ) {
                                        this.model.update(cx, |m, cx| {
                                            m.fail("Could not open code-server", e, cx);
                                        });
                                    }
                                }
                            })),
                    )
                    // Pause / Resume / Archive
                    .when(agent.state == AgentState::Working, |d| {
                        d.child(
                            btn("av-pause", BtnKind::Default, true)
                                .child("Pause")
                                .on_click(move |_, _, cx| {
                                    let client = m_pause.read(cx).client.clone();
                                    let id = aid_pause.clone();
                                    cx.background_executor()
                                        .spawn(async move {
                                            let _ = rpc::pause(&client, &id);
                                        })
                                        .detach();
                                }),
                        )
                    })
                    .when(can_resume(&agent), |d| {
                        let m_res = self.model.clone();
                        let aid_res = agent.id.clone();
                        d.child(
                            btn("av-resume", BtnKind::White, true)
                                .child("Resume")
                                .on_click(move |_, _, cx| {
                                    m_res.update(cx, |m, cx| m.resume_agent(aid_res.clone(), cx));
                                }),
                        )
                    })
                    .child(
                        btn("av-archive", BtnKind::Ghost, true)
                            .child("Archive")
                            .on_click(cx.listener({
                                let a_clone = agent.clone();
                                move |this, _, _, cx| {
                                    this.ask_archive(&a_clone, cx);
                                }
                            })),
                    )
                    .child(
                        btn("av-toggle-panel", BtnKind::Default, true)
                            .child(if self.panel_open { "Hide panel" } else { "Panel" })
                            .child(kbd(panel_kbd, false))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.panel_open = !this.panel_open;
                                if !this.panel_open {
                                    this.panel_expanded = false;
                                }
                                let open = this.panel_open;
                                this.model.update(cx, |m, _| {
                                    m.prefs.panel_open = open;
                                    m.prefs.save(&m.data_dir);
                                });
                                cx.notify();
                            })),
                    ),
            )
            // Question banner if asking
            .when_some(
                agent.question.clone().filter(|_| agent.state != AgentState::Exited),
                |d, q| d.child(self.render_question(&agent, &q, cx)),
            )
            // Main split body
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_row()
                    .when(!self.panel_expanded, |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .h_full()
                                .flex()
                                .flex_col()
                                .child(if mode == AgentMode::Chat {
                                    if let Some(chat) = &self.chat {
                                        chat.clone().into_any_element()
                                    } else {
                                        self.terminal.clone().into_any_element()
                                    }
                                } else {
                                    self.terminal.clone().into_any_element()
                                }),
                        )
                    })
                    .when(self.panel_open && !self.panel_expanded, |d| {
                        d.child(
                            div()
                                .id("av-divider")
                                .w(px(5.0))
                                .h_full()
                                .bg(theme::line())
                                .cursor_col_resize()
                                .hover(|s| s.bg(theme::line2()))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, _| {
                                        this.dragging_divider =
                                            Some((f32::from(ev.position.x), this.panel_width));
                                    }),
                                ),
                        )
                    })
                    .when(self.panel_open, |d| {
                        d.child(self.render_panel(&agent, &tabs, window, cx))
                    }),
            )
            // Dialogs
            .when_some(self.dialog, |d, dlg| {
                d.child(self.render_dialog(&agent, dlg, cx))
            })
            .into_any_element()
    }
}

impl AgentView {
    fn render_question(
        &self,
        agent: &Agent,
        q: &orpheus_core::question::Question,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let who = agent
            .bot
            .clone()
            .unwrap_or_else(|| kind_slug(agent.kind).to_string());
        let mono = theme::font_mono(cx);
        let is_perm = q.kind == QuestionKind::Permission;
        let options: Vec<(String, Answer)> = if q.kind == QuestionKind::Choice {
            q.options
                .iter()
                .enumerate()
                .map(|(i, lbl)| {
                    (
                        lbl.clone(),
                        Answer {
                            question_id: q.id.clone(),
                            choice: Some(i),
                            ..Default::default()
                        },
                    )
                })
                .collect()
        } else {
            let mut v = Vec::new();
            if q.complete {
                v.push((
                    "Allow".to_string(),
                    Answer {
                        question_id: q.id.clone(),
                        allow: Some(true),
                        ..Default::default()
                    },
                ));
            }
            v.push((
                "Deny".to_string(),
                Answer {
                    question_id: q.id.clone(),
                    allow: Some(false),
                    ..Default::default()
                },
            ));
            v
        };

        div()
            .p(px(14.0))
            .border_b_1()
            .border_color(theme::turn())
            .bg(theme::s2())
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::turn())
                    .child(dot(ColumnId::Turn))
                    .child(format!("{who} asks")),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .text_color(theme::text())
                    .child(q.text.clone()),
            )
            .when(!q.detail.is_empty(), |d| {
                d.child(
                    div()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(theme::sunken())
                        .border_1()
                        .border_color(theme::line())
                        .font_family(mono)
                        .text_size(px(12.0))
                        .text_color(theme::code())
                        .max_h(px(140.0))
                        .overflow_hidden()
                        .child(q.detail.clone()),
                )
            })
            .when(!q.complete, |d| {
                d.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::del())
                        .child("Command too large: check it and allow it in the terminal."),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.0))
                    .children(options.into_iter().enumerate().map(|(i, (lbl, ans))| {
                        let kind = if i == 0 && is_perm && q.complete {
                            BtnKind::Turn
                        } else {
                            BtnKind::Default
                        };
                        let m_ans = self.model.clone();
                        let aid = agent.id.clone();
                        let who_c = who.clone();
                        btn(("aq-opt", i), kind, false)
                            .child(kbd(format!("{}", i + 1), kind == BtnKind::Turn))
                            .child(lbl)
                            .on_click(move |_, _, cx| {
                                send_answer(m_ans.clone(), aid.clone(), who_c.clone(), ans.clone(), cx);
                            })
                    }))
                    .child(div().flex_1())
                    .when(!self.note_open, |d| {
                        d.child(
                            btn("aq-note-open", BtnKind::Ghost, false)
                                .child(if is_perm {
                                    "Deny with a note…"
                                } else {
                                    "Answer with a note…"
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.note_open = true;
                                    TextField::focus_entity(&this.note_input, window, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .when(agent.kind == AgentKind::Codex, |d| {
                        let m_rel = self.model.clone();
                        let aid = agent.id.clone();
                        let who_c = who.clone();
                        let qid = q.id.clone();
                        d.child(
                            btn("aq-release", BtnKind::Ghost, false)
                                .child("Answer in terminal")
                                .on_click(move |_, _, cx| {
                                    send_answer(
                                        m_rel.clone(),
                                        aid.clone(),
                                        who_c.clone(),
                                        Answer {
                                            question_id: qid.clone(),
                                            release: true,
                                            ..Default::default()
                                        },
                                        cx,
                                    );
                                }),
                        )
                    }),
            )
            .when(self.note_open, |d| {
                let m_send = self.model.clone();
                let aid = agent.id.clone();
                let who_c = who.clone();
                let qid = q.id.clone();
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(div().flex_1().child(self.note_input.clone()))
                        .child(
                            btn("aq-note-send", BtnKind::Default, false)
                                .child(if is_perm {
                                    "Deny and send"
                                } else {
                                    "Answer and send"
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let txt = this.note_input.read(cx).text().trim().to_string();
                                    if txt.is_empty() {
                                        return;
                                    }
                                    let ans = if is_perm {
                                        Answer {
                                            question_id: qid.clone(),
                                            allow: Some(false),
                                            message: Some(txt),
                                            ..Default::default()
                                        }
                                    } else {
                                        Answer {
                                            question_id: qid.clone(),
                                            message: Some(txt),
                                            ..Default::default()
                                        }
                                    };
                                    this.note_open = false;
                                    this.note_input.update(cx, |tf, cx| tf.set_text("", cx));
                                    send_answer(m_send.clone(), aid.clone(), who_c.clone(), ans, cx);
                                })),
                        ),
                )
            })
            .into_any_element()
    }

    fn render_panel(
        &self,
        agent: &Agent,
        tabs: &[PanelTab],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let changed = agent.added > 0 || agent.removed > 0;
        let col = column_of(agent.state);
        let mono = theme::font_mono(cx);

        let container = if self.panel_expanded {
            div().flex_1().min_w(px(0.0)).h_full()
        } else {
            div().w(px(self.panel_width)).flex_none().h_full()
        };

        container
            .flex()
            .flex_col()
            .bg(theme::s1())
            // Tab bar
            .child(
                div()
                    .h(px(44.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .flex_none()
                    .children(tabs.iter().enumerate().map(|(i, &t)| {
                        let active = self.panel_tab == t;
                        div()
                            .id(("ptab", i))
                            .h(px(44.0))
                            .px(px(10.0))
                            .border_b_2()
                            .border_color(if active {
                                theme::text()
                            } else {
                                gpui::transparent_black()
                            })
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .text_color(if active { theme::text() } else { theme::muted() })
                            .font_weight(if active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .cursor_pointer()
                            .child(t.label())
                            .when(t == PanelTab::Diff && changed, |d| {
                                d.child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_size(px(12.0))
                                        .flex()
                                        .flex_row()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .text_color(theme::done())
                                                .child(format!("+{}", agent.added)),
                                        )
                                        .child(
                                            div()
                                                .text_color(theme::del())
                                                .child(format!("−{}", agent.removed)),
                                        ),
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.panel_tab = t;
                                this.panel_width = this.model.read(cx).prefs.width_for(t);
                                if t != PanelTab::Diff {
                                    this.panel_expanded = false;
                                }
                                this.ensure_tab_loaded(cx);
                                cx.notify();
                            }))
                    }))
                    .child(div().flex_1())
                    .when(
                        self.panel_tab == PanelTab::Diff && (self.panel_expanded || changed),
                        |d| {
                            d.child(
                                btn("av-expand", BtnKind::Ghost, true)
                                    .child(if self.panel_expanded {
                                        "Restore"
                                    } else {
                                        "Expand"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.panel_expanded = !this.panel_expanded;
                                        cx.notify();
                                    })),
                            )
                        },
                    ),
            )
            // Ready-for-review banner on Diff tab
            .when(
                self.panel_tab == PanelTab::Diff
                    && (col == ColumnId::Done || col == ColumnId::Idle)
                    && agent.worktree.is_some()
                    && changed,
                |d| {
                    let a1 = agent.clone();
                    let a2 = agent.clone();
                    let pr_url = self.pr_url_override.clone();
                    d.child(
                        div()
                            .px(px(12.0))
                            .py(px(10.0))
                            .border_b_1()
                            .border_color(theme::line())
                            .bg(theme::done_soft())
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(dot(ColumnId::Done))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Ready for review."),
                            )
                            .child(div().flex_1())
                            .when_some(pr_url, |d, url| {
                                d.child(
                                    btn("rev-view-pr", BtnKind::Default, true)
                                        .child("View PR")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Err(e) = daemon_client::open_url(&url) {
                                                this.model.update(cx, |m, cx| {
                                                    m.fail("Could not open PR", e, cx);
                                                });
                                            }
                                        })),
                                )
                            })
                            .when(self.pr_url_override.is_none(), |d| {
                                d.child(
                                    btn("rev-open-pr", BtnKind::Default, true)
                                        .child("Open PR")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_pr_dialog(&a1, cx);
                                        })),
                                )
                            })
                            .child(
                                btn("rev-merge", BtnKind::White, true)
                                    .child("Approve and merge")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let _ = &a2;
                                        this.open_merge_dialog(cx);
                                    })),
                            ),
                    )
                },
            )
            // Tab content
            .child(match self.panel_tab {
                PanelTab::Info => self.render_info_tab(agent, cx),
                PanelTab::Diff => self.render_diff_tab(agent, window, cx),
                PanelTab::Pr => self.render_pr_tab(agent, cx),
            })
            .into_any_element()
    }

    fn render_info_tab(&self, agent: &Agent, cx: &mut Context<Self>) -> AnyElement {
        let st = self.model.read(cx);
        let lead = agent
            .parent
            .as_deref()
            .and_then(|pid| st.agents.get(pid))
            .cloned();
        let mut workers: Vec<Agent> = st
            .agents
            .values()
            .filter(|a| a.parent.as_deref() == Some(agent.id.as_str()))
            .cloned()
            .collect();
        workers.sort_by_key(|a| a.created_at);
        let messages: Vec<_> = st
            .messages
            .iter()
            .filter(|m| m.from_agent == agent.id || m.to_agent == agent.id)
            .cloned()
            .collect();
        let mono = theme::font_mono(cx);

        let fact = |label: &'static str, val: String| {
            div()
                .flex()
                .flex_row()
                .gap(px(12.0))
                .text_size(px(13.0))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_none()
                        .text_color(theme::muted())
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .font_family(mono.clone())
                        .text_size(px(12.0))
                        .text_color(theme::text())
                        .child(val),
                )
        };

        div()
            .id("info-scroll")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(16.0))
                    .border_b_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(fact(
                        if agent.worktree.is_some() {
                            "Worktree"
                        } else {
                            "Folder"
                        },
                        agent.cwd.clone(),
                    ))
                    .child(fact(
                        "Branch",
                        agent.branch.clone().unwrap_or_else(|| "no git".into()),
                    ))
                    .when(agent.kind != AgentKind::Shell, |d| {
                        let tok = total_tokens(&agent.total.tokens);
                        let spend_str = if tok > 0 {
                            format!(
                                "{} tokens · {} est. ({})",
                                compact_number(tok),
                                estimate(&agent.total),
                                breakdown(&agent.total.tokens)
                            )
                        } else {
                            "—".into()
                        };
                        d.child(fact(
                            "Subagents",
                            if agent.subagents > 0 {
                                format!("{} running", agent.subagents)
                            } else {
                                "none".into()
                            },
                        ))
                        .child(fact("Spend", spend_str))
                    })
                    .when_some(lead, |d, l| {
                        let lid = l.id.clone();
                        let m_lead = self.model.clone();
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .w(px(96.0))
                                        .text_size(px(13.0))
                                        .text_color(theme::muted())
                                        .child("Coordinator"),
                                )
                                .child(
                                    btn("info-lead", BtnKind::Ghost, true)
                                        .child(if l.title.is_empty() {
                                            "untitled".to_string()
                                        } else {
                                            l.title
                                        })
                                        .on_click(move |_, _, cx| {
                                            m_lead.update(cx, |m, cx| {
                                                m.open(
                                                    View::Agent {
                                                        id: lid.clone(),
                                                        initial_tab: None,
                                                    },
                                                    cx,
                                                );
                                            });
                                        }),
                                ),
                        )
                    })
                    .when_some(agent.report.as_ref(), |d, rep| {
                        d.child(fact(
                            "Report",
                            format!("{}: {}", rep.outcome.as_str(), rep.summary),
                        ))
                    })
                    .child(fact("Started", format_timestamp(agent.created_at))),
            )
            // Workers
            .when(!workers.is_empty(), |d| {
                d.child(
                    div()
                        .p(px(16.0))
                        .border_b_1()
                        .border_color(theme::line())
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.0))
                                .child(format!("Workers ({})", workers.len())),
                        )
                        .children(workers.into_iter().enumerate().map(|(wi, w)| {
                            let wid = w.id.clone();
                            let m_w = self.model.clone();
                            btn(("info-w", wi), BtnKind::Ghost, true)
                                .w_full()
                                .justify_between()
                                .child(dot(column_of(w.state)))
                                .child(if w.title.is_empty() {
                                    "untitled".to_string()
                                } else {
                                    w.title
                                })
                                .on_click(move |_, _, cx| {
                                    m_w.update(cx, |m, cx| {
                                        m.open(
                                            View::Agent {
                                                id: wid.clone(),
                                                initial_tab: None,
                                            },
                                            cx,
                                        );
                                    });
                                })
                        })),
                )
            })
            // Bot messages
            .when(!messages.is_empty(), |d| {
                d.child(
                    div()
                        .p(px(16.0))
                        .border_b_1()
                        .border_color(theme::line())
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.0))
                                .child(format!("Messages ({})", messages.len())),
                        )
                        .children(messages.into_iter().map(|m| {
                            div()
                                .p(px(10.0))
                                .rounded(px(8.0))
                                .bg(theme::s2())
                                .border_1()
                                .border_color(theme::line())
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_size(px(11.0))
                                        .text_color(theme::faint())
                                        .child(format!("{} → {}", m.from_name, m.to_name)),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(theme::text())
                                        .child(m.body),
                                )
                        })),
                )
            })
            // AI Info (memory, rules, skills, mcp, hooks)
            .when_some(self.ai_info.as_ref(), |d, info| {
                d.child(
                    div()
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .when_some(info.context.as_ref(), |d, ctx_use| {
                            d.child(fact(
                                "Context",
                                format!(
                                    "{} / {} tokens",
                                    compact_number(ctx_use.used_tokens),
                                    compact_number(ctx_use.window_tokens)
                                ),
                            ))
                        })
                        .when(!info.memory.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .child(format!("Memory ({})", info.memory.len())),
                                    )
                                    .children(info.memory.iter().map(|doc| {
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(12.0))
                                            .text_color(theme::muted())
                                            .child(format!("[{}] {}", doc.scope, doc.path))
                                    })),
                            )
                        })
                        .when(!info.rules.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .child(format!("Rules ({})", info.rules.len())),
                                    )
                                    .children(info.rules.iter().map(|doc| {
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(12.0))
                                            .text_color(theme::muted())
                                            .child(format!("[{}] {}", doc.scope, doc.path))
                                    })),
                            )
                        })
                        .when(!info.skills.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .child(format!("Skills ({})", info.skills.len())),
                                    )
                                    .children(info.skills.iter().map(|s| {
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(theme::muted())
                                            .child(format!("{} — {}", s.name, s.description))
                                    })),
                            )
                        })
                        .when(!info.mcp.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .child(format!("MCP servers ({})", info.mcp.len())),
                                    )
                                    .children(info.mcp.iter().map(|m| {
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(12.0))
                                            .text_color(theme::muted())
                                            .child(format!("[{}] {} ({}: {})", m.scope, m.name, m.transport, m.target))
                                    })),
                            )
                        })
                        .when(!info.hooks.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .child(format!("Hooks ({})", info.hooks.len())),
                                    )
                                    .children(info.hooks.iter().map(|h| {
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(12.0))
                                            .text_color(theme::faint())
                                            .child(format!(
                                                "[{}] {} → {}{}",
                                                h.scope,
                                                h.event,
                                                h.command,
                                                if h.orpheus { " (orpheus)" } else { "" }
                                            ))
                                    })),
                            )
                        })
                        .when(!info.problems.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .text_color(theme::del())
                                            .child("Config problems"),
                                    )
                                    .children(info.problems.iter().map(|p| {
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(12.0))
                                            .text_color(theme::del())
                                            .child(format!("{}: {}", p.path, p.error))
                                    })),
                            )
                        }),
                )
            })
            .into_any_element()
    }

    fn render_diff_tab(
        &self,
        agent: &Agent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(files) = self.diff_files.as_ref() else {
            return div()
                .p(px(16.0))
                .text_color(theme::faint())
                .child("loading…")
                .into_any_element();
        };
        if files.is_empty() {
            return div()
                .p(px(16.0))
                .text_color(theme::faint())
                .child("no changes")
                .into_any_element();
        }
        let selected = self
            .selected_file
            .as_deref()
            .and_then(|p| files.iter().find(|f| f.path == p))
            .unwrap_or(&files[0]);
        let parsed = parse_patch(&self.diff_patch);
        let lines = parsed.get(&selected.path).cloned().unwrap_or_default();
        let comments = self
            .model
            .read(cx)
            .reviews
            .get(&agent.id)
            .cloned()
            .unwrap_or_default();
        let total_added: u32 = files.iter().map(|f| f.added).sum();
        let total_removed: u32 = files.iter().map(|f| f.removed).sum();
        let mono = theme::font_mono(cx);

        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            // File list header
            .child(
                div()
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                btn("diff-toggle-files", BtnKind::Ghost, true)
                                    .child(if self.file_list_open { "▾" } else { "▸" })
                                    .child(format!(
                                        "{} {}",
                                        files.len(),
                                        if files.len() == 1 { "file" } else { "files" }
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.file_list_open = !this.file_list_open;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .font_family(mono.clone())
                                    .text_size(px(12.0))
                                    .flex()
                                    .flex_row()
                                    .gap(px(4.0))
                                    .child(div().text_color(theme::done()).child(format!("+{total_added}")))
                                    .child(div().text_color(theme::del()).child(format!("−{total_removed}"))),
                            )
                            .child(div().flex_1())
                            .when(!comments.is_empty(), |d| {
                                d.child(
                                    btn("diff-send-review", BtnKind::White, true)
                                        .child(format!("Request changes ({})", comments.len()))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.request_changes(cx);
                                        })),
                                )
                            }),
                    )
                    .when(self.file_list_open, |d| {
                        d.child(
                            div()
                                .id("diff-filelist")
                                .max_h(px(160.0))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .children(files.iter().enumerate().map(|(fi, f)| {
                                    let active = f.path == selected.path;
                                    let noted = comments
                                        .iter()
                                        .filter(|c| c.path == f.path)
                                        .count();
                                    let fpath = f.path.clone();
                                    div()
                                        .id(("dfile", fi))
                                        .h(px(30.0))
                                        .px(px(10.0))
                                        .rounded(px(6.0))
                                        .bg(if active {
                                            theme::s2()
                                        } else {
                                            gpui::transparent_black()
                                        })
                                        .hover(|s| s.bg(theme::s2()))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .font_family(mono.clone())
                                        .text_size(px(12.0))
                                        .text_color(if active {
                                            theme::text()
                                        } else {
                                            theme::muted()
                                        })
                                        .cursor_pointer()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .child(f.path.clone()),
                                        )
                                        .when(noted > 0, |d| {
                                            d.child(
                                                div()
                                                    .text_color(theme::turn())
                                                    .child(format!("{noted} ✎")),
                                            )
                                        })
                                        .child(div().text_color(theme::done()).child(format!("+{}", f.added)))
                                        .child(div().text_color(theme::del()).child(format!("−{}", f.removed)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.selected_file = Some(fpath.clone());
                                            this.comment_editing = None;
                                            cx.notify();
                                        }))
                                })),
                        )
                    }),
            )
            // Patch lines
            .child(
                div()
                    .id("diff-lines")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .bg(theme::sunken())
                    .py(px(6.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(12.0))
                            .py(px(6.0))
                            .font_family(mono.clone())
                            .text_size(px(12.0))
                            .text_color(theme::faint())
                            .child(selected.path.clone()),
                    )
                    .children(lines.into_iter().enumerate().map(|(li, line)| {
                        let bg = match line.kind {
                            DiffLineKind::Add => theme::done_soft(),
                            DiffLineKind::Del => theme::del_soft(),
                            DiffLineKind::Hunk => theme::s2(),
                            DiffLineKind::Context => gpui::transparent_black(),
                        };
                        let fg = match line.kind {
                            DiffLineKind::Hunk => theme::muted(),
                            _ => theme::code(),
                        };
                        let removed = line.kind == DiffLineKind::Del;
                        let line_num = if removed {
                            line.old.parse::<u64>().unwrap_or(0)
                        } else {
                            line.new.parse::<u64>().unwrap_or(0)
                        };
                        let existing = (line.kind != DiffLineKind::Hunk).then(|| {
                            comments
                                .iter()
                                .find(|c| c.same_line(&selected.path, line_num, removed))
                                .cloned()
                        }).flatten();
                        let is_editing = self.comment_editing.as_ref().is_some_and(|(p, l, r, _)| {
                            p == &selected.path && *l == line_num && *r == removed
                        });

                        let path_click = selected.path.clone();
                        let code_click = line.text.clone();
                        let existing_text = existing.as_ref().map(|c| c.text.clone()).unwrap_or_default();

                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id(("dline", li))
                                    .px(px(10.0))
                                    .bg(bg)
                                    .font_family(mono.clone())
                                    .text_size(px(12.0))
                                    .line_height(px(20.0))
                                    .flex()
                                    .flex_row()
                                    .gap(px(8.0))
                                    .when(line.kind != DiffLineKind::Hunk, |d| {
                                        d.cursor_pointer().on_click(cx.listener(
                                            move |this, _, window, cx| {
                                                this.comment_editing = Some((
                                                    path_click.clone(),
                                                    line_num,
                                                    removed,
                                                    code_click.clone(),
                                                ));
                                                this.comment_input
                                                    .update(cx, |tf, cx| tf.set_text(existing_text.clone(), cx));
                                                TextField::focus_entity(&this.comment_input, window, cx);
                                                cx.notify();
                                            },
                                        ))
                                    })
                                    .child(
                                        div()
                                            .w(px(34.0))
                                            .flex_none()
                                            .text_color(theme::faint())
                                            .child(line.old),
                                    )
                                    .child(
                                        div()
                                            .w(px(34.0))
                                            .flex_none()
                                            .text_color(theme::faint())
                                            .child(line.new),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_color(fg)
                                            .child(line.text),
                                    ),
                            )
                            .when_some(existing.filter(|_| !is_editing), |d, note| {
                                d.child(
                                    div()
                                        .mx(px(16.0))
                                        .my(px(4.0))
                                        .p(px(8.0))
                                        .rounded(px(8.0))
                                        .bg(theme::s2())
                                        .border_1()
                                        .border_color(theme::turn())
                                        .text_size(px(12.0))
                                        .text_color(theme::text())
                                        .child(note.text),
                                )
                            })
                            .when(is_editing, |d| {
                                d.child(
                                    div()
                                        .mx(px(16.0))
                                        .my(px(6.0))
                                        .p(px(10.0))
                                        .rounded(px(8.0))
                                        .bg(theme::s2())
                                        .border_1()
                                        .border_color(theme::line2())
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(self.comment_input.clone())
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .justify_end()
                                                .gap(px(6.0))
                                                .child(
                                                    btn("dc-cancel", BtnKind::Ghost, true)
                                                        .child("Cancel")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.comment_editing = None;
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    btn("dc-save", BtnKind::White, true)
                                                        .child("Save comment")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            if let Some((path, line_no, rem, code)) =
                                                                this.comment_editing.take()
                                                            {
                                                                let text = this
                                                                    .comment_input
                                                                    .read(cx)
                                                                    .text()
                                                                    .to_string();
                                                                let aid = this.agent_id.clone();
                                                                this.model.update(cx, |m, cx| {
                                                                    m.comment(
                                                                        &aid,
                                                                        DiffComment {
                                                                            path,
                                                                            line: line_no,
                                                                            removed: rem,
                                                                            code,
                                                                            text,
                                                                        },
                                                                        cx,
                                                                    );
                                                                });
                                                            }
                                                            cx.notify();
                                                        })),
                                                ),
                                        ),
                                )
                            })
                    })),
            )
            .into_any_element()
    }

    fn render_pr_tab(&self, agent: &Agent, cx: &mut Context<Self>) -> AnyElement {
        let mono = theme::font_mono(cx);
        let a_clone = agent.clone();
        let auto_btn = opt_pill("pr-autofix", agent.auto_fix)
            .child(toggle_switch(agent.auto_fix))
            .child("Auto-fix")
            .on_click(cx.listener({
                let next = !agent.auto_fix;
                move |this, _, _, cx| {
                    let client = this.model.read(cx).client.clone();
                    let id = this.agent_id.clone();
                    cx.spawn(async move |this, cx: &mut AsyncApp| {
                        let res = cx
                            .background_executor()
                            .spawn(async move { rpc::set_auto_fix(&client, &id, next) })
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            if let Err(e) = res {
                                this.model.update(cx, |m, cx| {
                                    m.fail("Could not update auto-fix", e, cx);
                                });
                            }
                        });
                    })
                    .detach();
                }
            }));

        if let Some(err) = &self.pr_error {
            return div()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_color(theme::del()).child(err.clone()))
                .child(
                    btn("pr-retry", BtnKind::Default, true)
                        .child("Refresh")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.load_pr_status(cx);
                            cx.notify();
                        })),
                )
                .into_any_element();
        }

        let Some(maybe_pr) = &self.pr_status else {
            return div()
                .p(px(16.0))
                .text_color(theme::faint())
                .child("Checking pull request…")
                .into_any_element();
        };

        let Some(pr) = maybe_pr else {
            return div()
                .p(px(16.0))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .text_color(theme::muted())
                        .child("No pull request is open for this branch yet."),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(
                            btn("pr-open-new", BtnKind::White, true)
                                .child("Open pull request")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_pr_dialog(&a_clone, cx);
                                })),
                        )
                        .child(auto_btn),
                )
                .into_any_element();
        };

        let pr_url = pr.url.clone();
        let picked_vec: Vec<String> = self.pr_picked.iter().cloned().collect();

        div()
            .id("pr-scroll")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        btn("pr-link", BtnKind::Default, true)
                            .child(format!("PR #{}", pr.number))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Err(e) = daemon_client::open_url(&pr_url) {
                                    this.model.update(cx, |m, cx| {
                                        m.fail("Could not open link", e, cx);
                                    });
                                }
                            })),
                    )
                    .child(auto_btn)
                    .child(div().flex_1())
                    .child(
                        btn("pr-refresh", BtnKind::Ghost, true)
                            .child("Refresh")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.load_pr_status(cx);
                                cx.notify();
                            })),
                    ),
            )
            .when(!pr.checks.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.0))
                                .child("Checks"),
                        )
                        .children(pr.checks.iter().enumerate().map(|(ci, c)| {
                            let picked = self.pr_picked.contains(&c.key);
                            let key = c.key.clone();
                            let col = match c.outcome {
                                CheckOutcome::Passed => ColumnId::Done,
                                CheckOutcome::Failed => ColumnId::Turn,
                                CheckOutcome::Pending => ColumnId::Working,
                                CheckOutcome::Skipped => ColumnId::Idle,
                            };
                            div()
                                .id(("prc", ci))
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(8.0))
                                .bg(if picked { theme::s3() } else { theme::s2() })
                                .border_1()
                                .border_color(if picked {
                                    theme::line2()
                                } else {
                                    theme::line()
                                })
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.pr_picked.remove(&key) {
                                        this.pr_picked.insert(key.clone());
                                    }
                                    cx.notify();
                                }))
                                .child(dot(col))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_size(px(13.0))
                                        .child(c.name.clone()),
                                )
                                .when(c.sent, |d| {
                                    d.child(
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(11.0))
                                            .text_color(theme::faint())
                                            .child("sent"),
                                    )
                                })
                        })),
                )
            })
            .when(!pr.comments.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.0))
                                .child("Review comments"),
                        )
                        .children(pr.comments.iter().enumerate().map(|(ci, c)| {
                            let picked = self.pr_picked.contains(&c.key);
                            let key = c.key.clone();
                            div()
                                .id(("prcm", ci))
                                .p(px(10.0))
                                .rounded(px(8.0))
                                .bg(if picked { theme::s3() } else { theme::s2() })
                                .border_1()
                                .border_color(if picked {
                                    theme::line2()
                                } else {
                                    theme::line()
                                })
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.pr_picked.remove(&key) {
                                        this.pr_picked.insert(key.clone());
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_size(px(11.0))
                                        .text_color(theme::faint())
                                        .child(format!(
                                            "{}{}",
                                            c.author,
                                            c.path
                                                .as_deref()
                                                .map(|p| format!(" · {p}"))
                                                .unwrap_or_default()
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(theme::text())
                                        .child(c.body.clone()),
                                )
                        })),
                )
            })
            .when(!picked_vec.is_empty(), |d| {
                d.child(
                    btn("pr-send-fb", BtnKind::White, false)
                        .child(if self.pr_busy {
                            "Sending…".to_string()
                        } else {
                            format!("Send {} selected to agent", picked_vec.len())
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.pr_busy {
                                return;
                            }
                            this.pr_busy = true;
                            let client = this.model.read(cx).client.clone();
                            let id = this.agent_id.clone();
                            let keys = picked_vec.clone();
                            cx.spawn(async move |this, cx: &mut AsyncApp| {
                                let res = cx
                                    .background_executor()
                                    .spawn(async move { rpc::send_pr_feedback(&client, &id, &keys) })
                                    .await;
                                let _ = this.update(cx, |this, cx| {
                                    this.pr_busy = false;
                                    match res {
                                        Ok(()) => {
                                            this.model.update(cx, |m, cx| {
                                                m.toast("Sent to the agent.", None, false, cx);
                                            });
                                            this.load_pr_status(cx);
                                        }
                                        Err(e) => {
                                            this.model.update(cx, |m, cx| {
                                                m.fail("Nothing was sent", e, cx);
                                            });
                                        }
                                    }
                                    cx.notify();
                                });
                            })
                            .detach();
                        })),
                )
            })
            .into_any_element()
    }

    fn render_dialog(
        &self,
        agent: &Agent,
        dlg: AgentDialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mono = theme::font_mono(cx);
        let close_view = cx.entity().downgrade();

        let body: AnyElement = match dlg {
            AgentDialog::Archive { uncommitted } => div()
                .p(px(22.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Archive task?"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme::muted())
                        .child(if uncommitted > 0 {
                            format!("The worktree has {uncommitted} uncommitted changes. Removing it cannot be undone.")
                        } else {
                            "You can keep or remove the git worktree. Its branch stays.".into()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            btn("dlg-arch-cancel", BtnKind::Ghost, false)
                                .child("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.dialog = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            btn("dlg-arch-keep", BtnKind::Default, false)
                                .child("Keep worktree")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.run_archive(false, false, cx);
                                })),
                        )
                        .child(
                            btn("dlg-arch-rm", BtnKind::DangerSolid, false)
                                .child("Remove worktree")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.run_archive(true, uncommitted > 0, cx);
                                })),
                        ),
                )
                .into_any_element(),

            AgentDialog::PullRequest => div()
                .p(px(22.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Open pull request"),
                )
                .child(
                    div()
                        .font_family(mono)
                        .text_size(px(12.0))
                        .text_color(theme::faint())
                        .child(format!(
                            "{} → {}. The branch is pushed to origin first.",
                            agent.branch.as_deref().unwrap_or(""),
                            self.pr_base
                        )),
                )
                .child(self.pr_title_input.clone())
                .child(self.pr_body_input.clone())
                .child(
                    opt_pill("pr-draft-opt", self.pr_draft_flag)
                        .self_start()
                        .child(toggle_switch(self.pr_draft_flag))
                        .child("Draft")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pr_draft_flag = !this.pr_draft_flag;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            btn("dlg-pr-cancel", BtnKind::Ghost, false)
                                .child("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.dialog = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            btn("dlg-pr-go", BtnKind::White, false)
                                .child(if self.pr_creating {
                                    "Opening…"
                                } else {
                                    "Open pull request"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let title = this.pr_title_input.read(cx).text().trim().to_string();
                                    if this.pr_creating || title.is_empty() {
                                        return;
                                    }
                                    let body = this.pr_body_input.read(cx).text().to_string();
                                    let draft = this.pr_draft_flag;
                                    let client = this.model.read(cx).client.clone();
                                    let id = this.agent_id.clone();
                                    this.pr_creating = true;
                                    cx.notify();
                                    cx.spawn(async move |this, cx: &mut AsyncApp| {
                                        let res = cx
                                            .background_executor()
                                            .spawn(async move {
                                                rpc::create_pr(&client, &id, &title, &body, draft)
                                            })
                                            .await;
                                        let _ = this.update(cx, |this, cx| {
                                            this.pr_creating = false;
                                            match res {
                                                Ok(url) => {
                                                    this.pr_url_override = Some(url);
                                                    this.dialog = None;
                                                    this.model.update(cx, |m, cx| {
                                                        m.toast(
                                                            "Pull request opened.",
                                                            None,
                                                            false,
                                                            cx,
                                                        );
                                                    });
                                                }
                                                Err(e) => {
                                                    this.model.update(cx, |m, cx| {
                                                        m.fail(
                                                            "The pull request was not opened",
                                                            e,
                                                            cx,
                                                        );
                                                    });
                                                }
                                            }
                                            cx.notify();
                                        });
                                    })
                                    .detach();
                                })),
                        ),
                )
                .into_any_element(),

            AgentDialog::Merge => {
                let blocker_msg = self.merge_plan.as_ref().and_then(|p| p.blocker).map(|b| {
                    match b {
                        Blocker::Dirty => "The worktree has uncommitted changes.",
                        Blocker::Unpushed => "The branch has commits the PR hasn't received yet. Push first.",
                        Blocker::NotOnBase => "The base branch is not checked out in the project folder.",
                        Blocker::BaseDirty => "The project folder has uncommitted changes.",
                        Blocker::Empty => "There are no new commits to merge.",
                    }
                });
                let ready = self
                    .merge_plan
                    .as_ref()
                    .is_some_and(|p| p.blocker.is_none())
                    && !self.merge_busy;

                div()
                    .p(px(22.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Approve and merge"),
                    )
                    .when_some(self.merge_plan.as_ref(), |d, plan| {
                        d.child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(12.0))
                                .text_color(theme::muted())
                                .child(format!(
                                    "{} → {} ({} commits · +{} −{})",
                                    plan.branch, plan.base, plan.commits, agent.added, agent.removed
                                )),
                        )
                    })
                    .when_some(blocker_msg, |d, msg| {
                        d.child(div().text_size(px(13.0)).text_color(theme::del()).child(msg))
                    })
                    .when_some(self.merge_error.clone(), |d, err| {
                        d.child(
                            div()
                                .p(px(10.0))
                                .rounded(px(6.0))
                                .bg(theme::sunken())
                                .font_family(mono)
                                .text_size(px(12.0))
                                .text_color(theme::del())
                                .child(err),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .children(
                                [
                                    (Method::Squash, "Squash"),
                                    (Method::Merge, "Merge commit"),
                                    (Method::Rebase, "Rebase"),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(mi, (m, lbl))| {
                                    opt_pill(("m-meth", mi), self.merge_method == m)
                                        .child(lbl)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.merge_method = m;
                                            cx.notify();
                                        }))
                                }),
                            ),
                    )
                    .child(
                        opt_pill("m-cleanup", self.merge_cleanup)
                            .self_start()
                            .child(toggle_switch(self.merge_cleanup))
                            .child("Archive and remove worktree after merge")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.merge_cleanup = !this.merge_cleanup;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                btn("dlg-m-cancel", BtnKind::Ghost, false)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dialog = None;
                                        cx.notify();
                                    })),
                            )
                            .when(ready, |d| {
                                d.child(
                                    btn("dlg-m-go", BtnKind::White, false)
                                        .child(if self.merge_busy {
                                            "Merging…"
                                        } else {
                                            "Approve and merge"
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let Some(plan) = this.merge_plan.clone() else {
                                                return;
                                            };
                                            if plan.blocker.is_some() || this.merge_busy {
                                                return;
                                            }
                                            this.merge_busy = true;
                                            this.merge_error = None;
                                            cx.notify();
                                            let client = this.model.read(cx).client.clone();
                                            let id = this.agent_id.clone();
                                            let method = this.merge_method;
                                            let cleanup = this.merge_cleanup;
                                            cx.spawn(async move |this, cx: &mut AsyncApp| {
                                                let res = cx
                                                    .background_executor()
                                                    .spawn(async move {
                                                        rpc::merge(
                                                            &client,
                                                            &id,
                                                            plan.pr,
                                                            &plan.head,
                                                            method,
                                                        )
                                                    })
                                                    .await;
                                                let _ = this.update(cx, |this, cx| {
                                                    this.merge_busy = false;
                                                    match res {
                                                        Ok(()) => {
                                                            this.dialog = None;
                                                            this.model.update(cx, |m, cx| {
                                                                m.toast(
                                                                    format!(
                                                                        "Merged into {}.",
                                                                        plan.base
                                                                    ),
                                                                    None,
                                                                    false,
                                                                    cx,
                                                                );
                                                            });
                                                            if cleanup {
                                                                this.run_archive(true, false, cx);
                                                            }
                                                        }
                                                        Err(e) => {
                                                            this.merge_error = Some(format!("{e:#}"));
                                                        }
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                            .detach();
                                        })),
                                )
                            }),
                    )
                    .into_any_element()
            }
        };

        dialog_scrim(
            "av-dlg-scrim",
            600.0,
            move |_, cx| {
                let _ = close_view.update(cx, |this, cx| {
                    this.dialog = None;
                    cx.notify();
                });
            },
            body,
        )
        .into_any_element()
    }
}
