//! Settings view matching `app/src/views/Settings.tsx`.

use std::collections::BTreeMap;

use gpui::{AnyElement, AsyncApp, Context, Entity, FontWeight, KeyDownEvent, Window, div, prelude::*, px};
use orpheus_core::prices::Price;
use orpheus_core::agent::AgentKind;
use orpheus_core::settings::Settings;

use crate::daemon_client::{self, FoundEditor};
use crate::rpc;
use crate::state::AppModel;
use crate::state::board::{KINDS, efforts_for_kind};
use crate::state::shortcuts::{ACTIONS, Action, combo_for, combo_of_keystroke};
use crate::state::View;
use crate::theme;
use crate::ui::primitives::{BtnKind, agent_icon, btn, kbd, opt_pill, toggle_switch};
use crate::ui::text_input::TextField;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    Agents,
    Saving,
    AutoFix,
    Workers,
    Worktrees,
    Editor,
    Notifications,
    Shortcuts,
    Prices,
}

const PAGES: [(SettingsPage, &str, &str); 9] = [
    (
        SettingsPage::Agents,
        "Agents",
        "Used by new tasks. A bot's own model and effort come first.",
    ),
    (
        SettingsPage::Saving,
        "Token saving",
        "For tasks started with “Save tokens”.",
    ),
    (
        SettingsPage::AutoFix,
        "Auto-fix CI",
        "Sends new failed checks and review comments automatically, up to 3 times.",
    ),
    (
        SettingsPage::Workers,
        "Stuck workers",
        "After this long without moving, a worker's coordinator is told.",
    ),
    (
        SettingsPage::Worktrees,
        "Worktrees",
        "Where new worktrees are created. Existing worktrees stay where they are.",
    ),
    (
        SettingsPage::Editor,
        "Editor",
        "Edit a task's files by hand in your own editor or code-server in the browser.",
    ),
    (
        SettingsPage::Notifications,
        "Notifications",
        "Shown when an agent needs you or finishes.",
    ),
    (
        SettingsPage::Shortcuts,
        "Shortcuts",
        "Click one and press the new combination. Esc cancels.",
    ),
    (
        SettingsPage::Prices,
        "Prices",
        "USD per million tokens, to estimate spend. Yours replace built-in prices.",
    ),
];

pub struct SettingsView {
    model: Entity<AppModel>,
    page: SettingsPage,
    search_input: Entity<TextField>,
    recording_shortcut: Option<Action>,
    editors: Vec<FoundEditor>,
    builtin_prices: BTreeMap<String, Price>,
    worktrees_input: Entity<TextField>,
    editor_cmd_input: Entity<TextField>,
    server_path_input: Entity<TextField>,
    claude_model_input: Entity<TextField>,
    codex_model_input: Entity<TextField>,
    opencode_model_input: Entity<TextField>,
    antigravity_model_input: Entity<TextField>,
    price_name_input: Entity<TextField>,
    price_in_input: Entity<TextField>,
    price_out_input: Entity<TextField>,
}

impl SettingsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        let s = model.read(cx).settings.clone();
        let search_input = cx.new(|cx| TextField::new("Search settings…", cx).text_size(13.0));
        let worktrees_input = cx.new(|cx| {
            TextField::new("~/.orpheus/worktrees (default)", cx)
                .monospace(true)
                .with_text(s.worktrees_dir.clone().unwrap_or_default())
        });
        let editor_cmd_input = cx.new(|cx| {
            TextField::new("Auto-detected editor command", cx)
                .monospace(true)
                .with_text(s.editor.open_command.clone().unwrap_or_default())
        });
        let server_path_input = cx.new(|cx| {
            TextField::new("Path to code-server binary (optional)", cx)
                .monospace(true)
                .with_text(s.editor.server_path.clone().unwrap_or_default())
        });
        let claude_model_input = cx.new(|cx| {
            TextField::new("Default model", cx)
                .monospace(true)
                .with_text(s.claude.model.clone().unwrap_or_default())
        });
        let codex_model_input = cx.new(|cx| {
            TextField::new("Default model", cx)
                .monospace(true)
                .with_text(s.codex.model.clone().unwrap_or_default())
        });
        let opencode_model_input = cx.new(|cx| {
            TextField::new("Default model", cx)
                .monospace(true)
                .with_text(s.opencode.model.clone().unwrap_or_default())
        });
        let antigravity_model_input = cx.new(|cx| {
            TextField::new("Default model", cx)
                .monospace(true)
                .with_text(s.antigravity.model.clone().unwrap_or_default())
        });
        let price_name_input = cx.new(|cx| TextField::new("model name", cx).monospace(true));
        let price_in_input = cx.new(|cx| TextField::new("input $/1M", cx).monospace(true));
        let price_out_input = cx.new(|cx| TextField::new("output $/1M", cx).monospace(true));

        let editors = daemon_client::detect_editors();
        let client = model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let prices = cx
                .background_executor()
                .spawn(async move { rpc::price_table(&client).unwrap_or_default() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.builtin_prices = prices;
                cx.notify();
            });
        })
        .detach();

        Self {
            model,
            page: SettingsPage::Agents,
            search_input,
            recording_shortcut: None,
            editors,
            builtin_prices: BTreeMap::new(),
            worktrees_input,
            editor_cmd_input,
            server_path_input,
            claude_model_input,
            codex_model_input,
            opencode_model_input,
            antigravity_model_input,
            price_name_input,
            price_in_input,
            price_out_input,
        }
    }

    fn save_with(&self, f: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let mut next = self.model.read(cx).settings.clone();
        f(&mut next);
        let client = self.model.read(cx).client.clone();
        let weak = self.model.downgrade();
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::save_settings(&client, &next) })
                .await;
            let _ = weak.update(cx, |m, cx| match res {
                Ok(saved) => {
                    m.settings = saved;
                    cx.notify();
                }
                Err(e) => m.fail("The settings were not saved", e, cx),
            });
        })
        .detach();
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.recording_shortcut else {
            return;
        };
        if ev.keystroke.key == "escape" {
            self.recording_shortcut = None;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if let Some(combo) = combo_of_keystroke(&ev.keystroke) {
            self.recording_shortcut = None;
            self.save_with(
                |s| {
                    s.shortcuts.insert(action.id().into(), combo);
                },
                cx,
            );
            cx.notify();
            cx.stop_propagation();
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.model.read(cx).settings.clone();
        let query = self.search_input.read(cx).text().trim().to_lowercase();
        let m_back = self.model.clone();
        let (_, title, hint) = PAGES
            .iter()
            .find(|(p, _, _)| *p == self.page)
            .copied()
            .unwrap();
        let mono = theme::font_mono(cx);

        div()
            .size_full()
            .bg(theme::bg())
            .flex()
            .flex_row()
            .on_key_down(cx.listener(Self::on_key_down))
            // Left nav
            .child(
                div()
                    .w(px(240.0))
                    .flex_none()
                    .h_full()
                    .p(px(14.0))
                    .border_r_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        btn("set-back", BtnKind::Ghost, false)
                            .self_start()
                            .child("← Back to app")
                            .on_click(move |_, _, cx| {
                                m_back.update(cx, |m, cx| m.open(View::Board, cx));
                            }),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Settings"),
                    )
                    .child(self.search_input.clone())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(PAGES.iter().enumerate().filter(|(_, (_, name, h))| {
                                query.is_empty()
                                    || name.to_lowercase().contains(&query)
                                    || h.to_lowercase().contains(&query)
                            }).map(|(pi, &(page, name, _))| {
                                let active = self.page == page;
                                div()
                                    .id(("setnav", pi))
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .bg(if active {
                                        theme::s2()
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .hover(|st| st.bg(theme::s2()).text_color(theme::text()))
                                    .flex()
                                    .items_center()
                                    .text_color(if active {
                                        theme::text()
                                    } else {
                                        theme::muted()
                                    })
                                    .font_weight(if active {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .cursor_pointer()
                                    .child(name)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.page = page;
                                        this.recording_shortcut = None;
                                        cx.notify();
                                    }))
                            })),
                    ),
            )
            // Right content
            .child(
                div()
                    .id("set-scroll")
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .overflow_y_scroll()
                    .p(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(
                        div()
                            .max_w(px(680.0))
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(div().text_size(px(13.0)).text_color(theme::muted()).child(hint)),
                    )
                    .child(
                        div()
                            .max_w(px(680.0))
                            .flex()
                            .flex_col()
                            .gap(px(16.0))
                            .child(self.render_page(&s, &mono, cx)),
                    ),
            )
    }
}

impl SettingsView {
    fn render_page(
        &self,
        s: &Settings,
        mono: &gpui::SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.page {
            SettingsPage::Agents => div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(setting_row(
                    "Default agent",
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.0))
                        .children(KINDS.iter().enumerate().map(|(i, &(k, lbl))| {
                            opt_pill(("sa-def", i), s.default_agent == k)
                                .child(agent_icon(k, 15.0))
                                .child(lbl)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_with(|st| st.default_agent = k, cx);
                                }))
                        }))
                        .into_any_element(),
                ))
                .child(setting_row(
                    "Claude Code model & effort",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(8.0))
                                .child(div().flex_1().child(self.claude_model_input.clone()))
                                .child(
                                    btn("sa-cm-save", BtnKind::Default, false)
                                        .child("Save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let v = this.claude_model_input.read(cx).text().trim().to_string();
                                            this.save_with(
                                                |st| st.claude.model = (!v.is_empty()).then_some(v),
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(6.0))
                                .children(efforts_for_kind(AgentKind::Claude).iter().enumerate().map(|(ei, &eff)| {
                                    let active = s.claude.effort.as_deref() == Some(eff);
                                    opt_pill(("sa-ce", ei), active)
                                        .h(px(28.0))
                                        .child(eff)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.save_with(
                                                |st| {
                                                    st.claude.effort = if active {
                                                        None
                                                    } else {
                                                        Some(eff.to_string())
                                                    }
                                                },
                                                cx,
                                            );
                                        }))
                                })),
                        )
                        .into_any_element(),
                ))
                .child(setting_row(
                    "Codex model & effort",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(8.0))
                                .child(div().flex_1().child(self.codex_model_input.clone()))
                                .child(
                                    btn("sa-xm-save", BtnKind::Default, false)
                                        .child("Save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let v = this.codex_model_input.read(cx).text().trim().to_string();
                                            this.save_with(
                                                |st| st.codex.model = (!v.is_empty()).then_some(v),
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(6.0))
                                .children(efforts_for_kind(AgentKind::Codex).iter().enumerate().map(|(ei, &eff)| {
                                    let active = s.codex.effort.as_deref() == Some(eff);
                                    opt_pill(("sa-xe", ei), active)
                                        .h(px(28.0))
                                        .child(eff)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.save_with(
                                                |st| {
                                                    st.codex.effort = if active {
                                                        None
                                                    } else {
                                                        Some(eff.to_string())
                                                    }
                                                },
                                                cx,
                                            );
                                        }))
                                })),
                        )
                        .into_any_element(),
                ))
                .child(setting_row(
                    "OpenCode model",
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(div().flex_1().child(self.opencode_model_input.clone()))
                        .child(
                            btn("sa-om-save", BtnKind::Default, false)
                                .child("Save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let v = this.opencode_model_input.read(cx).text().trim().to_string();
                                    this.save_with(
                                        |st| st.opencode.model = (!v.is_empty()).then_some(v),
                                        cx,
                                    );
                                })),
                        )
                        .into_any_element(),
                ))
                .child(setting_row(
                    "Antigravity CLI model & effort",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(8.0))
                                .child(div().flex_1().child(self.antigravity_model_input.clone()))
                                .child(
                                    btn("sa-am-save", BtnKind::Default, false)
                                        .child("Save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let v = this.antigravity_model_input.read(cx).text().trim().to_string();
                                            this.save_with(
                                                |st| st.antigravity.model = (!v.is_empty()).then_some(v),
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(6.0))
                                .children(efforts_for_kind(AgentKind::Antigravity).iter().enumerate().map(|(ei, &eff)| {
                                    let active = s.antigravity.effort.as_deref() == Some(eff);
                                    opt_pill(("sa-ae", ei), active)
                                        .h(px(28.0))
                                        .child(eff)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.save_with(
                                                |st| {
                                                    st.antigravity.effort = if active {
                                                        None
                                                    } else {
                                                        Some(eff.to_string())
                                                    }
                                                },
                                                cx,
                                            );
                                        }))
                                })),
                        )
                        .into_any_element(),
                ))
                .into_any_element(),

            SettingsPage::Saving => div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    opt_pill("ss-def", s.saving.enabled)
                        .self_start()
                        .child(toggle_switch(s.saving.enabled))
                        .child("Save tokens by default")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_with(|st| st.saving.enabled = !st.saving.enabled, cx);
                        })),
                )
                .child(
                    opt_pill("ss-brief", s.saving.brief)
                        .self_start()
                        .child(toggle_switch(s.saving.brief))
                        .child("Ask for short answers in system prompt")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_with(|st| st.saving.brief = !st.saving.brief, cx);
                        })),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(12.0))
                        .text_color(theme::muted())
                        .child(format!(
                            "Max thread messages: {} · Max live agents: {}",
                            s.saving.max_thread_messages, s.saving.max_live_agents
                        )),
                )
                .into_any_element(),

            SettingsPage::AutoFix => div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    opt_pill("saf-on", s.auto_fix.enabled)
                        .self_start()
                        .child(toggle_switch(s.auto_fix.enabled))
                        .child("Turn auto-fix on for tasks with a worktree")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_with(|st| st.auto_fix.enabled = !st.auto_fix.enabled, cx);
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().text_color(theme::muted()).child("Minutes between checks:"))
                        .children([1u32, 3, 5, 10].into_iter().enumerate().map(|(i, mins)| {
                            opt_pill(("saf-m", i), s.auto_fix.minutes == mins)
                                .h(px(28.0))
                                .child(format!("{mins}m"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_with(|st| st.auto_fix.minutes = mins, cx);
                                }))
                        })),
                )
                .into_any_element(),

            SettingsPage::Workers => div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().text_color(theme::muted()).child("Minutes waiting:"))
                        .children([5u32, 10, 15, 30].into_iter().enumerate().map(|(i, mins)| {
                            opt_pill(("sw-w", i), s.workers.waiting_minutes == mins)
                                .h(px(28.0))
                                .child(format!("{mins}m"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_with(|st| st.workers.waiting_minutes = mins, cx);
                                }))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().text_color(theme::muted()).child("Minutes quiet:"))
                        .children([15u32, 30, 60].into_iter().enumerate().map(|(i, mins)| {
                            opt_pill(("sw-q", i), s.workers.quiet_minutes == mins)
                                .h(px(28.0))
                                .child(format!("{mins}m"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_with(|st| st.workers.quiet_minutes = mins, cx);
                                }))
                        })),
                )
                .into_any_element(),

            SettingsPage::Worktrees => div()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .child(div().flex_1().child(self.worktrees_input.clone()))
                .child(
                    btn("swt-pick", BtnKind::Default, false)
                        .child("Browse")
                        .on_click(cx.listener(|_this, _, _, cx| {
                            let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                                files: false,
                                directories: true,
                                multiple: false,
                                prompt: Some("Worktrees folder".into()),
                            });
                            cx.spawn(async move |this, cx: &mut AsyncApp| {
                                let picked = rx
                                    .await
                                    .ok()
                                    .and_then(Result::ok)
                                    .flatten()
                                    .and_then(|v| v.into_iter().next());
                                if let Some(path) = picked {
                                    let p = path.to_string_lossy().into_owned();
                                    let _ = this.update(cx, |this, cx| {
                                        this.worktrees_input
                                            .update(cx, |tf, cx| tf.set_text(p.clone(), cx));
                                        this.save_with(|st| st.worktrees_dir = Some(p), cx);
                                    });
                                }
                            })
                            .detach();
                        })),
                )
                .child(
                    btn("swt-save", BtnKind::White, false)
                        .child("Save")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let v = this.worktrees_input.read(cx).text().trim().to_string();
                            this.save_with(
                                |st| st.worktrees_dir = (!v.is_empty()).then_some(v),
                                cx,
                            );
                        })),
                )
                .into_any_element(),

            SettingsPage::Editor => div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .when(!self.editors.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(self.editors.iter().enumerate().map(|(ei, ed)| {
                                let cmd = ed.command.clone();
                                let active = s.editor.open_command.as_deref() == Some(cmd.as_str());
                                opt_pill(("sed-det", ei), active)
                                    .h(px(28.0))
                                    .child(ed.label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let c = cmd.clone();
                                        this.editor_cmd_input
                                            .update(cx, |tf, cx| tf.set_text(c.clone(), cx));
                                        this.save_with(
                                            |st| st.editor.open_command = Some(c),
                                            cx,
                                        );
                                    }))
                            })),
                    )
                })
                .child(setting_row(
                    "Editor command",
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(div().flex_1().child(self.editor_cmd_input.clone()))
                        .child(
                            btn("sed-save", BtnKind::White, false)
                                .child("Save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let v = this.editor_cmd_input.read(cx).text().trim().to_string();
                                    this.save_with(
                                        |st| st.editor.open_command = (!v.is_empty()).then_some(v),
                                        cx,
                                    );
                                })),
                        )
                        .into_any_element(),
                ))
                .child(setting_row(
                    "code-server binary (opens in browser)",
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(div().flex_1().child(self.server_path_input.clone()))
                        .child(
                            btn("sed-srv-save", BtnKind::Default, false)
                                .child("Save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let v = this.server_path_input.read(cx).text().trim().to_string();
                                    this.save_with(
                                        |st| st.editor.server_path = (!v.is_empty()).then_some(v),
                                        cx,
                                    );
                                })),
                        )
                        .into_any_element(),
                ))
                .into_any_element(),

            SettingsPage::Notifications => div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    opt_pill("sn-needs", s.notifications.needs_you)
                        .self_start()
                        .child(toggle_switch(s.notifications.needs_you))
                        .child("When an agent needs me")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_with(
                                |st| st.notifications.needs_you = !st.notifications.needs_you,
                                cx,
                            );
                        })),
                )
                .child(
                    opt_pill("sn-done", s.notifications.done)
                        .self_start()
                        .child(toggle_switch(s.notifications.done))
                        .child("When an agent finishes")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_with(|st| st.notifications.done = !st.notifications.done, cx);
                        })),
                )
                .into_any_element(),

            SettingsPage::Shortcuts => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(ACTIONS.iter().enumerate().map(|(i, def)| {
                    let recording = self.recording_shortcut == Some(def.action);
                    let combo = combo_for(def.action, &s.shortcuts);
                    let has_custom = s.shortcuts.contains_key(def.action.id());
                    let action = def.action;

                    div()
                        .p(px(12.0))
                        .rounded(px(10.0))
                        .bg(theme::s2())
                        .border_1()
                        .border_color(if recording {
                            theme::text()
                        } else {
                            theme::line()
                        })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().flex_1().child(def.label))
                        .when(has_custom, |d| {
                            d.child(
                                btn(("sk-rst", i), BtnKind::Ghost, true)
                                    .child("Reset")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.save_with(
                                            |st| {
                                                st.shortcuts.remove(action.id());
                                            },
                                            cx,
                                        );
                                    })),
                            )
                        })
                        .child(
                            btn(("sk-rec", i), BtnKind::Default, true)
                                .child(if recording {
                                    div().text_color(theme::muted()).child("Press keys…").into_any_element()
                                } else {
                                    kbd(combo, false).into_any_element()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.recording_shortcut = Some(action);
                                    cx.notify();
                                })),
                        )
                }))
                .into_any_element(),

            SettingsPage::Prices => div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(div().flex_1().child(self.price_name_input.clone()))
                        .child(div().w(px(110.0)).child(self.price_in_input.clone()))
                        .child(div().w(px(110.0)).child(self.price_out_input.clone()))
                        .child(
                            btn("sp-add", BtnKind::White, false)
                                .child("Set price")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let name = this.price_name_input.read(cx).text().trim().to_string();
                                    let input = this
                                        .price_in_input
                                        .read(cx)
                                        .text()
                                        .trim()
                                        .parse::<f64>()
                                        .unwrap_or(0.0);
                                    let output = this
                                        .price_out_input
                                        .read(cx)
                                        .text()
                                        .trim()
                                        .parse::<f64>()
                                        .unwrap_or(0.0);
                                    if name.is_empty() {
                                        return;
                                    }
                                    this.save_with(
                                        |st| {
                                            st.prices.insert(
                                                name,
                                                Price {
                                                    input,
                                                    output,
                                                    cache_read: input * 0.1,
                                                    cache_write: input * 1.25,
                                                },
                                            );
                                        },
                                        cx,
                                    );
                                })),
                        ),
                )
                .children(s.prices.iter().enumerate().map(|(i, (name, p))| {
                    let n = name.clone();
                    div()
                        .p(px(10.0))
                        .rounded(px(8.0))
                        .bg(theme::s2())
                        .border_1()
                        .border_color(theme::line())
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().flex_1().font_family(mono.clone()).child(name.clone()))
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(12.0))
                                .text_color(theme::muted())
                                .child(format!("in ${:.2} / out ${:.2}", p.input, p.output)),
                        )
                        .child(
                            btn(("sp-del", i), BtnKind::Ghost, true)
                                .child("Remove")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let k = n.clone();
                                    this.save_with(
                                        |st| {
                                            st.prices.remove(&k);
                                        },
                                        cx,
                                    );
                                })),
                        )
                }))
                .when(!self.builtin_prices.is_empty(), |d| {
                    d.child(
                        div()
                            .pt(px(8.0))
                            .border_t_1()
                            .border_color(theme::line())
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme::faint())
                                    .child("Built-in list prices (USD / 1M tokens)"),
                            )
                            .children(self.builtin_prices.iter().map(|(name, p)| {
                                div()
                                    .flex()
                                    .flex_row()
                                    .font_family(mono.clone())
                                    .text_size(px(12.0))
                                    .text_color(theme::muted())
                                    .child(div().flex_1().child(name.clone()))
                                    .child(format!("in ${:.2} · out ${:.2}", p.input, p.output))
                            })),
                    )
                })
                .into_any_element(),
        }
    }
}

fn setting_row(label: &'static str, control: AnyElement) -> gpui::Div {
    div()
        .p(px(14.0))
        .rounded(px(10.0))
        .bg(theme::s2())
        .border_1()
        .border_color(theme::line())
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text())
                .child(label),
        )
        .child(control)
}
