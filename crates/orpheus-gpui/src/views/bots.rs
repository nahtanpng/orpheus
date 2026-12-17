//! Bots management view matching `app/src/views/Bots.tsx` and `BotForm.tsx`.

use std::collections::{BTreeMap, HashSet};

use gpui::{AnyElement, AsyncApp, Context, Entity, FontWeight, Window, div, img, prelude::*, px};
use orpheus_core::agent::AgentKind;
use orpheus_core::bots::{Bot, BotSpec};

use crate::assets::AVATARS;
use crate::rpc;
use crate::state::AppModel;
use crate::state::board::{ColumnId, column_of, efforts_for_kind};
use crate::state::View;
use crate::theme;
use crate::ui::dialog::dialog_scrim;
use crate::ui::primitives::{BtnKind, agent_icon, avatar, btn, opt_pill};
use crate::ui::text_input::TextField;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocFile {
    Soul,
    Memory,
}

impl DocFile {
    fn filename(self) -> &'static str {
        match self {
            DocFile::Soul => "SOUL.md",
            DocFile::Memory => "MEMORY.md",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BotFormMode {
    Create,
    Edit,
}

pub struct BotsView {
    model: Entity<AppModel>,
    selected: Option<String>,
    file: DocFile,
    editing_doc: bool,
    doc_input: Entity<TextField>,
    form: Option<BotFormMode>,
    deleting: Option<Bot>,
    // Form state
    form_name: Entity<TextField>,
    form_role: Entity<TextField>,
    form_model: Entity<TextField>,
    form_agent: AgentKind,
    form_effort: String,
    form_avatar: String,
}

impl BotsView {
    pub fn new(initial: Option<String>, model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        model.read(cx);
        model.update(cx, |m, cx| m.reload_bots(cx));
        let doc_input = cx.new(|cx| {
            TextField::new("Markdown instructions…", cx)
                .multiline(true)
                .monospace(true)
                .text_size(13.0)
                .min_height(320.0)
        });
        let form_name = cx.new(|cx| TextField::new("lume", cx).monospace(true));
        let form_role = cx.new(|cx| TextField::new("In one line: what this bot does", cx));
        let form_model = cx.new(|cx| TextField::new("Default (optional)", cx).monospace(true));

        Self {
            model,
            selected: initial,
            file: DocFile::Soul,
            editing_doc: false,
            doc_input,
            form: None,
            deleting: None,
            form_name,
            form_role,
            form_model,
            form_agent: AgentKind::Claude,
            form_effort: String::new(),
            form_avatar: AVATARS[0].to_string(),
        }
    }

    fn open_form(&mut self, mode: BotFormMode, bot: Option<&Bot>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(b) = bot {
            self.form_name.update(cx, |tf, cx| tf.set_text(b.name.clone(), cx));
            self.form_role.update(cx, |tf, cx| tf.set_text(b.role.clone(), cx));
            self.form_model.update(cx, |tf, cx| {
                tf.set_text(b.model.clone().unwrap_or_default(), cx);
            });
            self.form_agent = b.agent;
            self.form_effort = b.effort.clone().unwrap_or_default();
            self.form_avatar = b
                .avatar
                .clone()
                .filter(|a| AVATARS.contains(&a.as_str()))
                .unwrap_or_else(|| AVATARS[0].into());
        } else {
            self.form_name.update(cx, |tf, cx| tf.set_text("", cx));
            self.form_role.update(cx, |tf, cx| tf.set_text("", cx));
            self.form_model.update(cx, |tf, cx| tf.set_text("", cx));
            self.form_agent = AgentKind::Claude;
            self.form_effort.clear();
            self.form_avatar = AVATARS[0].into();
            TextField::focus_entity(&self.form_name, window, cx);
        }
        self.form = Some(mode);
        cx.notify();
    }

    fn save_doc(&mut self, bot_name: String, cx: &mut Context<Self>) {
        let content = self.doc_input.read(cx).text().to_string();
        let file = self.file.filename().to_string();
        let client = self.model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::save_bot_doc(&client, &bot_name, &file, &content) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(saved) => {
                    this.editing_doc = false;
                    this.model.update(cx, |m, cx| {
                        m.reload_bots(cx);
                        m.toast(format!("{} of {} saved.", this.file.filename(), saved.name), None, false, cx);
                    });
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("The file was not saved", e, cx));
                }
            });
        })
        .detach();
    }

    fn save_bot(&mut self, create: bool, cx: &mut Context<Self>) {
        let name = self.form_name.read(cx).text().trim().to_string();
        if !orpheus_core::bots::valid_name(&name) {
            self.model.update(cx, |m, cx| {
                m.toast(
                    "Invalid bot name",
                    Some("Use letters, numbers, - and _, not starting with -.".into()),
                    true,
                    cx,
                );
            });
            return;
        }
        let role = self.form_role.read(cx).text().trim().to_string();
        let model = self.form_model.read(cx).text().trim().to_string();
        let spec = BotSpec {
            name: name.clone(),
            role,
            agent: self.form_agent,
            model: (!model.is_empty()).then_some(model),
            effort: (!self.form_effort.is_empty()).then(|| self.form_effort.clone()),
            avatar: Some(self.form_avatar.clone()),
        };
        let client = self.model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::save_bot(&client, &spec, create) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(_) => {
                    this.selected = Some(name.clone());
                    this.form = None;
                    this.model.update(cx, |m, cx| {
                        m.reload_bots(cx);
                        m.toast(format!("Bot {name} saved."), None, false, cx);
                    });
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("The bot was not saved", e, cx));
                }
            });
        })
        .detach();
    }

    fn remove_bot(&mut self, name: String, cx: &mut Context<Self>) {
        let client = self.model.read(cx).client.clone();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::remove_bot(&client, &name) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(()) => {
                    this.deleting = None;
                    this.selected = None;
                    this.model.update(cx, |m, cx| {
                        m.reload_bots(cx);
                        m.toast("Bot removed.", None, false, cx);
                    });
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not remove bot", e, cx));
                }
            });
        })
        .detach();
    }
}

impl Render for BotsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.model.read(cx);
        let bots = st.bots.clone();
        let agents = st.agents.clone();
        let messages = st.messages.clone();
        let current = self
            .selected
            .as_deref()
            .and_then(|n| bots.iter().find(|b| b.name == n))
            .or_else(|| bots.first())
            .cloned();
        let mono = theme::font_mono(cx);

        let mut threads: BTreeMap<String, Vec<orpheus_core::messages::Message>> = BTreeMap::new();
        for m in messages {
            threads.entry(m.thread.clone()).or_default().push(m);
        }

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
            // Top bar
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
                            .child("Bots"),
                    )
                    .when(!bots.is_empty(), |d| {
                        d.child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(12.0))
                                .text_color(theme::faint())
                                .child(format!("{} created", bots.len())),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        btn("bots-new", BtnKind::White, false)
                            .child("+ New bot")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_form(BotFormMode::Create, None, window, cx);
                            })),
                    ),
            )
            // Empty or 3-column body
            .when(current.is_none(), |d| {
                d.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .max_w(px(420.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(14.0))
                                .child(img("sprites/filo-sleeping.svg").w(px(138.0)).h(px(126.0)))
                                .child(
                                    div()
                                        .text_size(px(20.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("No bots yet"),
                                )
                                .child(
                                    div()
                                        .text_color(theme::muted())
                                        .text_center()
                                        .child("A bot is an agent with its own role and memory, able to talk to the others."),
                                )
                                .child(
                                    btn("bots-empty-new", BtnKind::White, false)
                                        .child("Create bot")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_form(BotFormMode::Create, None, window, cx);
                                        })),
                                ),
                        ),
                )
            })
            .when_some(current.clone(), |d, bot| {
                let doc_text = match self.file {
                    DocFile::Soul => bot.soul.clone(),
                    DocFile::Memory => bot.memory.clone(),
                };
                let bot_tag = format!("bot:{}", bot.name);
                let bot_threads: Vec<_> = threads
                    .values()
                    .filter(|t| {
                        t.iter()
                            .any(|m| m.from_name == bot_tag || m.to_name == bot_tag)
                    })
                    .rev()
                    .cloned()
                    .collect();

                d.child(
                    div()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex()
                        .flex_row()
                        // Bot list
                        .child(
                            div()
                                .id("bots-list-scroll")
                                .w(px(260.0))
                                .flex_none()
                                .h_full()
                                .border_r_1()
                                .border_color(theme::line())
                                .p(px(12.0))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .children(bots.iter().enumerate().map(|(bi, b)| {
                                    let active = b.name == bot.name;
                                    let bname = b.name.clone();
                                    let running = agents
                                        .values()
                                        .filter(|a| {
                                            a.bot.as_deref() == Some(b.name.as_str())
                                                && column_of(a.state) != ColumnId::Idle
                                        })
                                        .count();
                                    div()
                                        .id(("bcard", bi))
                                        .p(px(10.0))
                                        .rounded(px(10.0))
                                        .bg(theme::s2())
                                        .border_1()
                                        .border_color(if active {
                                            theme::text()
                                        } else {
                                            theme::line()
                                        })
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.0))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.selected = Some(bname.clone());
                                            this.editing_doc = false;
                                            cx.notify();
                                        }))
                                        .child(avatar(
                                            b.avatar.as_deref().or(Some(&b.name)),
                                            40.0,
                                        ))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    div()
                                                        .font_family(mono.clone())
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .child(b.name.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(theme::muted())
                                                        .overflow_hidden()
                                                        .whitespace_nowrap()
                                                        .child(if b.role.is_empty() {
                                                            crate::state::board::kind_slug(b.agent)
                                                                .to_string()
                                                        } else {
                                                            b.role.clone()
                                                        }),
                                                ),
                                        )
                                        .when(running > 0, |d| {
                                            d.child(
                                                div()
                                                    .font_family(mono.clone())
                                                    .text_size(px(12.0))
                                                    .text_color(theme::faint())
                                                    .child(running.to_string()),
                                            )
                                        })
                                })),
                        )
                        // Center doc viewer/editor
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .h_full()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .h(px(44.0))
                                        .px(px(16.0))
                                        .border_b_1()
                                        .border_color(theme::line())
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .flex_none()
                                        .children([DocFile::Soul, DocFile::Memory].into_iter().enumerate().map(|(fi, f)| {
                                            let active = self.file == f;
                                            div()
                                                .id(("bfile", fi))
                                                .h(px(44.0))
                                                .px(px(10.0))
                                                .border_b_2()
                                                .border_color(if active {
                                                    theme::text()
                                                } else {
                                                    gpui::transparent_black()
                                                })
                                                .flex()
                                                .items_center()
                                                .font_family(mono.clone())
                                                .text_color(if active {
                                                    theme::text()
                                                } else {
                                                    theme::muted()
                                                })
                                                .cursor_pointer()
                                                .child(f.filename())
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.file = f;
                                                    this.editing_doc = false;
                                                    cx.notify();
                                                }))
                                        }))
                                        .child(div().flex_1())
                                        .when(!self.editing_doc, |d| {
                                            let bot_edit = bot.clone();
                                            let dt = doc_text.clone();
                                            d.child(
                                                btn("bdoc-cfg", BtnKind::Ghost, true)
                                                    .child("Configure")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.open_form(
                                                                BotFormMode::Edit,
                                                                Some(&bot_edit),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                            )
                                            .child(
                                                btn("bdoc-edit", BtnKind::Default, true)
                                                    .child("Edit")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.editing_doc = true;
                                                            this.doc_input
                                                                .update(cx, |tf, cx| tf.set_text(dt.clone(), cx));
                                                            TextField::focus_entity(&this.doc_input, window, cx);
                                                            cx.notify();
                                                        },
                                                    )),
                                            )
                                        })
                                        .when(self.editing_doc, |d| {
                                            let bname = bot.name.clone();
                                            d.child(
                                                btn("bdoc-cancel", BtnKind::Ghost, true)
                                                    .child("Cancel")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.editing_doc = false;
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                btn("bdoc-save", BtnKind::White, true)
                                                    .child("Save")
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.save_doc(bname.clone(), cx);
                                                    })),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .id("bdoc-scroll")
                                        .flex_1()
                                        .min_h(px(0.0))
                                        .overflow_y_scroll()
                                        .p(px(20.0))
                                        .child(if self.editing_doc {
                                            self.doc_input.clone().into_any_element()
                                        } else {
                                            div()
                                                .font_family(mono.clone())
                                                .text_size(px(13.0))
                                                .line_height(px(22.0))
                                                .text_color(if doc_text.is_empty() {
                                                    theme::faint()
                                                } else {
                                                    theme::code()
                                                })
                                                .child(if doc_text.is_empty() {
                                                    "empty".to_string()
                                                } else {
                                                    doc_text
                                                })
                                                .into_any_element()
                                        }),
                                ),
                        )
                        // Right conversations panel
                        .child(
                            div()
                                .w(px(300.0))
                                .flex_none()
                                .h_full()
                                .border_l_1()
                                .border_color(theme::line())
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .h(px(44.0))
                                        .px(px(16.0))
                                        .border_b_1()
                                        .border_color(theme::line())
                                        .flex()
                                        .items_center()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Recent conversations"),
                                )
                                .child(
                                    div()
                                        .id("bconv-scroll")
                                        .flex_1()
                                        .min_h(px(0.0))
                                        .overflow_y_scroll()
                                        .p(px(12.0))
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .when(bot_threads.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .font_family(mono.clone())
                                                    .text_size(px(12.0))
                                                    .text_color(theme::faint())
                                                    .child("no conversations"),
                                            )
                                        })
                                        .children(bot_threads.into_iter().enumerate().map(|(ti, t)| {
                                            let last = t.last().unwrap();
                                            let mut senders: HashSet<String> = HashSet::new();
                                            for m in &t {
                                                senders.insert(
                                                    m.from_name
                                                        .strip_prefix("bot:")
                                                        .unwrap_or(&m.from_name)
                                                        .to_string(),
                                                );
                                            }
                                            let participants = senders
                                                .into_iter()
                                                .collect::<Vec<_>>()
                                                .join(" · ");
                                            let target = [
                                                last.to_agent.clone(),
                                                last.from_agent.clone(),
                                            ]
                                            .into_iter()
                                            .find(|id| agents.contains_key(id));
                                            let m_open = self.model.clone();

                                            div()
                                                .id(("bthread", ti))
                                                .p(px(12.0))
                                                .rounded(px(10.0))
                                                .bg(theme::s2())
                                                .border_1()
                                                .border_color(theme::line())
                                                .flex()
                                                .flex_col()
                                                .gap(px(4.0))
                                                .when_some(target, |d, tid| {
                                                    d.cursor_pointer()
                                                        .hover(|s| s.border_color(theme::line2()))
                                                        .on_click(move |_, _, cx| {
                                                            m_open.update(cx, |m, cx| {
                                                                m.open(
                                                                    View::Agent {
                                                                        id: tid.clone(),
                                                                        initial_tab: None,
                                                                    },
                                                                    cx,
                                                                );
                                                            });
                                                        })
                                                })
                                                .child(
                                                    div()
                                                        .font_family(mono.clone())
                                                        .text_size(px(11.0))
                                                        .text_color(theme::faint())
                                                        .child(participants),
                                                )
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(13.0))
                                                        .child(if t[0].subject.is_empty() {
                                                            "conversation".to_string()
                                                        } else {
                                                            t[0].subject.clone()
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(theme::muted())
                                                        .max_h(px(36.0))
                                                        .overflow_hidden()
                                                        .child(last.body.clone()),
                                                )
                                        })),
                                ),
                        ),
                )
            })
            // BotForm modal
            .when_some(self.form, |d, mode| {
                let create = mode == BotFormMode::Create;
                let close_weak = cx.entity().downgrade();
                let current_bot = current.clone();
                let efforts = efforts_for_kind(self.form_agent);

                let body: AnyElement = div()
                    .p(px(22.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(avatar(Some(&self.form_avatar), 44.0))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(18.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(if create { "New bot" } else { "Configure bot" }),
                                    )
                                    .child(
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(12.0))
                                            .text_color(theme::faint())
                                            .child(format!("bot:{}", self.form_name.read(cx).text())),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(div().text_size(px(12.0)).text_color(theme::muted()).child("Name"))
                                    .child(self.form_name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(div().text_size(px(12.0)).text_color(theme::muted()).child("Role"))
                                    .child(self.form_role.clone()),
                            ),
                    )
                    // Avatar gallery
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(div().text_size(px(12.0)).text_color(theme::muted()).child("Avatar"))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .children(AVATARS.iter().enumerate().map(|(ai, &av)| {
                                        let on = self.form_avatar == av;
                                        div()
                                            .id(("bav", ai))
                                            .p(px(4.0))
                                            .rounded(px(8.0))
                                            .border_1()
                                            .border_color(if on {
                                                theme::text()
                                            } else {
                                                theme::line()
                                            })
                                            .bg(theme::s2())
                                            .cursor_pointer()
                                            .child(avatar(Some(av), 32.0))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.form_avatar = av.to_string();
                                                cx.notify();
                                            }))
                                    })),
                            ),
                    )
                    // Agent + model + effort
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(
                                opt_pill("bf-claude", self.form_agent == AgentKind::Claude)
                                    .child(agent_icon(AgentKind::Claude, 15.0))
                                    .child("Claude")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.form_agent = AgentKind::Claude;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                opt_pill("bf-codex", self.form_agent == AgentKind::Codex)
                                    .child(agent_icon(AgentKind::Codex, 15.0))
                                    .child("Codex")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.form_agent = AgentKind::Codex;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                opt_pill("bf-open", self.form_agent == AgentKind::OpenCode)
                                    .child(agent_icon(AgentKind::OpenCode, 15.0))
                                    .child("OpenCode")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.form_agent = AgentKind::OpenCode;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                opt_pill("bf-anti", self.form_agent == AgentKind::Antigravity)
                                    .child(agent_icon(AgentKind::Antigravity, 15.0))
                                    .child("Antigravity")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.form_agent = AgentKind::Antigravity;
                                        cx.notify();
                                    })),
                            )
                            .child(div().w(px(180.0)).child(self.form_model.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.0))
                            .children(efforts.iter().enumerate().map(|(ei, &eff)| {
                                opt_pill(("bf-eff", ei), self.form_effort == eff)
                                    .h(px(28.0))
                                    .child(eff)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.form_effort = if this.form_effort == eff {
                                            String::new()
                                        } else {
                                            eff.to_string()
                                        };
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .when(!create, |d| {
                                let bdel = current_bot.clone();
                                d.child(
                                    btn("bf-delete", BtnKind::Danger, false)
                                        .child("Delete")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.form = None;
                                            this.deleting = bdel.clone();
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(div().flex_1())
                            .child(
                                btn("bf-cancel", BtnKind::Ghost, false)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.form = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                btn("bf-save", BtnKind::White, false)
                                    .child("Save bot")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.save_bot(create, cx);
                                    })),
                            ),
                    )
                    .into_any_element();

                d.child(dialog_scrim(
                    "bot-form-scrim",
                    660.0,
                    move |_, cx| {
                        let _ = close_weak.update(cx, |this, cx| {
                            this.form = None;
                            cx.notify();
                        });
                    },
                    body,
                ))
            })
            // Delete confirmation
            .when_some(self.deleting.clone(), |d, bdel| {
                let close_weak = cx.entity().downgrade();
                let bname = bdel.name.clone();
                let body: AnyElement = div()
                    .p(px(22.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Delete bot {}?", bdel.name)),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme::muted())
                            .child("Its bot.json, SOUL.md, and MEMORY.md folder will be removed."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                btn("bdel-cancel", BtnKind::Ghost, false)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.deleting = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                btn("bdel-go", BtnKind::DangerSolid, false)
                                    .child("Delete bot")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_bot(bname.clone(), cx);
                                    })),
                            ),
                    )
                    .into_any_element();

                d.child(dialog_scrim(
                    "bot-del-scrim",
                    460.0,
                    move |_, cx| {
                        let _ = close_weak.update(cx, |this, cx| {
                            this.deleting = None;
                            cx.notify();
                        });
                    },
                    body,
                ))
            })
    }
}
