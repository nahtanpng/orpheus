//! Spend & Plan Limits view matching `app/src/views/Spend.tsx` and `PlanLimits.tsx`.

use gpui::{AnyElement, AsyncApp, Context, Entity, FontWeight, Window, div, img, prelude::*, px};
use orpheus_core::hub::SpendReport;
use orpheus_core::spend::Sum;

use crate::rpc;
use crate::state::AppModel;
use crate::state::board::{
    LimitState, Period, base_name, breakdown, clock, compact_number, elapsed, estimate,
    limit_state, money, now_ms, period_start, provider_label, total_tokens,
};
use crate::state::View;
use crate::theme;
use crate::ui::primitives::opt_pill;

const MODES: [(Option<bool>, &str); 3] = [
    (None, "All tasks"),
    (Some(true), "Saving"),
    (Some(false), "Normal"),
];

const PERIODS: [(Period, &str); 4] = [
    (Period::Today, "Today"),
    (Period::Days7, "7 days"),
    (Period::Days30, "30 days"),
    (Period::All, "All"),
];

pub struct SpendView {
    model: Entity<AppModel>,
    period: Period,
    saving: Option<bool>,
    report: Option<SpendReport>,
    loaded_key: Option<(Period, Option<bool>)>,
}

impl SpendView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            model,
            period: Period::Days7,
            saving: None,
            report: None,
            loaded_key: None,
        };
        view.load(cx);
        view
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.loaded_key = Some((self.period, self.saving));
        let client = self.model.read(cx).client.clone();
        let since = period_start(self.period);
        let saving = self.saving;
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            let res = cx
                .background_executor()
                .spawn(async move { rpc::spend_report(&client, since.as_deref(), saving) })
                .await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(report) => {
                    this.report = Some(report);
                    cx.notify();
                }
                Err(e) => {
                    this.model
                        .update(cx, |m, cx| m.fail("Could not add up the spend", e, cx));
                }
            });
        })
        .detach();
    }
}

impl Render for SpendView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.loaded_key != Some((self.period, self.saving)) {
            self.load(cx);
        }

        let mono = theme::font_mono(cx);
        let now = now_ms();
        let mut usage = self.model.read(cx).usage.clone();
        usage.sort_by_key(|u| provider_label(u.provider));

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
                            .child("Spend"),
                    )
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(12.0))
                            .text_color(theme::faint())
                            .child("estimated from list prices"),
                    ),
            )
            // Filter bar
            .child(
                div()
                    .px(px(24.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(theme::line())
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(6.0))
                    .flex_none()
                    .children(MODES.iter().enumerate().map(|(i, &(val, lbl))| {
                        opt_pill(("sp-mode", i), self.saving == val)
                            .child(lbl)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.saving = val;
                                this.load(cx);
                            }))
                    }))
                    .child(div().flex_1())
                    .children(PERIODS.iter().enumerate().map(|(i, &(per, lbl))| {
                        opt_pill(("sp-per", i), self.period == per)
                            .child(lbl)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.period = per;
                                this.load(cx);
                            }))
                    })),
            )
            // Scroll body
            .child(
                div()
                    .id("spend-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    // Plan limits
                    .child(
                        div()
                            .max_w(px(760.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Plan limits"),
                            )
                            .when(usage.is_empty(), |d| {
                                d.child(
                                    div()
                                        .font_family(mono.clone())
                                        .text_size(px(12.0))
                                        .text_color(theme::faint())
                                        .child("Nothing reported yet. The numbers arrive when a provider reports a Claude, Codex, or Antigravity plan."),
                                )
                            })
                            .children(usage.iter().map(|u| {
                                let name = provider_label(u.provider);
                                let age = elapsed(u.updated_at, now);
                                div()
                                    .p(px(12.0))
                                    .rounded(px(10.0))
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
                                            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                                            .child(div().flex_1())
                                            .child(
                                                div()
                                                    .font_family(mono.clone())
                                                    .text_size(px(12.0))
                                                    .text_color(theme::faint())
                                                    .child(if age == "now" {
                                                        "updated now".into()
                                                    } else {
                                                        format!("updated {age} ago")
                                                    }),
                                            ),
                                    )
                                    .children(u.windows.iter().map(|w| {
                                        let state = limit_state(w, now);
                                        let used = if state == LimitState::Reset {
                                            0.0
                                        } else {
                                            w.used_percent.clamp(0.0, 100.0)
                                        };
                                        let bar_color = match state {
                                            LimitState::Reached => theme::del(),
                                            LimitState::Near => theme::turn(),
                                            _ => theme::text(),
                                        };
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(div().w(px(90.0)).text_size(px(13.0)).child(w.label.clone()))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .h(px(6.0))
                                                    .rounded_full()
                                                    .bg(theme::s3())
                                                    .overflow_hidden()
                                                    .child(
                                                        div()
                                                            .h_full()
                                                            .w(gpui::relative(used as f32 / 100.0))
                                                            .bg(bar_color),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w(px(44.0))
                                                    .font_family(mono.clone())
                                                    .text_size(px(13.0))
                                                    .text_color(theme::text())
                                                    .child(if state == LimitState::Reset {
                                                        "—".into()
                                                    } else {
                                                        format!("{}%", used.floor() as u64)
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .w(px(140.0))
                                                    .font_family(mono.clone())
                                                    .text_size(px(12.0))
                                                    .text_color(theme::faint())
                                                    .child(w.resets_at.map_or_else(String::new, |at| {
                                                        format!(
                                                            "{} {}",
                                                            if state == LimitState::Reset {
                                                                "reset"
                                                            } else {
                                                                "resets"
                                                            },
                                                            clock(at, now)
                                                        )
                                                    })),
                                            )
                                    }))
                            })),
                    )
                    // Report
                    .when_some(self.report.as_ref(), |d, report| {
                        if report.tasks.is_empty() {
                            return d.child(
                                div()
                                    .py(px(32.0))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(img("sprites/filo.svg").w(px(46.0)).h(px(42.0)))
                                    .child(
                                        div()
                                            .text_color(theme::faint())
                                            .child("Nothing spent in this period."),
                                    ),
                            );
                        }
                        let avg = report.total.usd / report.tasks.len() as f64;
                        d.child(
                            div()
                                .max_w(px(760.0))
                                .flex()
                                .flex_col()
                                .gap(px(24.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .text_size(px(28.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(estimate(&report.total)),
                                        )
                                        .child(
                                            div()
                                                .font_family(mono.clone())
                                                .text_size(px(12.0))
                                                .text_color(theme::faint())
                                                .child(format!(
                                                    "{} {}, {} each on average · {} tokens · {}",
                                                    report.tasks.len(),
                                                    if report.tasks.len() == 1 {
                                                        "task"
                                                    } else {
                                                        "tasks"
                                                    },
                                                    money(avg),
                                                    compact_number(total_tokens(&report.total.tokens)),
                                                    breakdown(&report.total.tokens),
                                                )),
                                        ),
                                )
                                .child(spend_group(
                                    "Projects",
                                    report.projects.iter().map(|p| {
                                        spend_line(base_name(&p.name).into(), None, &p.sum, &mono)
                                    }),
                                ))
                                .when(!report.bots.is_empty(), |d| {
                                    d.child(spend_group(
                                        "Bots",
                                        report
                                            .bots
                                            .iter()
                                            .map(|b| spend_line(b.name.clone(), None, &b.sum, &mono)),
                                    ))
                                })
                                .child(spend_group(
                                    "Tasks",
                                    report.tasks.iter().enumerate().map(|(ti, t)| {
                                        let detail = format!(
                                            "{} · {}{}{}{}",
                                            t.who,
                                            base_name(&t.project),
                                            if t.saving { " · saving" } else { "" },
                                            if t.archived { " · archived" } else { "" },
                                            t.team
                                                .as_ref()
                                                .map(|s| format!(" · {} with workers", estimate(s)))
                                                .unwrap_or_default(),
                                        );
                                        let title = if t.title.is_empty() {
                                            "untitled".to_string()
                                        } else {
                                            t.title.clone()
                                        };
                                        let row = spend_line(title, Some(detail), &t.sum, &mono);
                                        if t.archived {
                                            row
                                        } else {
                                            let tid = t.id.clone();
                                            let m_open = self.model.clone();
                                            div()
                                                .id(("sp-task", ti))
                                                .cursor_pointer()
                                                .child(row)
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
                                                .into_any_element()
                                        }
                                    }),
                                )),
                        )
                    }),
            )
    }
}

fn spend_group(
    title: &'static str,
    rows: impl Iterator<Item = AnyElement>,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .children(rows)
}

fn spend_line(
    name: String,
    detail: Option<String>,
    sum: &Sum,
    mono: &gpui::SharedString,
) -> AnyElement {
    div()
        .p(px(12.0))
        .rounded(px(10.0))
        .bg(theme::s2())
        .border_1()
        .border_color(theme::line())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(theme::text())
                        .child(name),
                )
                .when_some(detail, |d, det| {
                    d.child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(12.0))
                            .text_color(theme::faint())
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(det),
                    )
                }),
        )
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(12.0))
                .text_color(theme::faint())
                .child(format!("{} tokens", compact_number(total_tokens(&sum.tokens)))),
        )
        .child(
            div()
                .w(px(130.0))
                .font_family(mono.clone())
                .text_size(px(13.0))
                .text_color(theme::text())
                .child(estimate(sum)),
        )
        .into_any_element()
}
