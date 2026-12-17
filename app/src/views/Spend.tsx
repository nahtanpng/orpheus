import { useEffect, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { PlanLimits } from "../components/PlanLimits";
import { Filo } from "../components/Sprite";
import { api, type SpendReport, type Sum } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { baseName, breakdown, compact, estimate, money, type Period, periodStart, totalTokens } from "../store/board";

const MODES = [[null, "all"], [true, "saving"], [false, "normal"]] as const;
const PERIODS: Period[] = ["today", "7d", "30d", "all"];

export function SpendView() {
  const t = useT();
  const { fail, open } = useApp.getState();
  const [period, setPeriod] = useState<Period>("7d");
  const [saving, setSaving] = useState<boolean | null>(null);
  const [report, setReport] = useState<SpendReport>();
  // Loads again when an agent spends more or the prices change.
  const spent = useApp(useShallow((s) => Object.values(s.agents).map((a) => `${totalTokens(a.total.tokens)}/${a.total.usd}`)));
  const prices = useApp((s) => s.settings.prices);

  useEffect(() => {
    let stale = false;
    api
      .spendReport(periodStart(period, new Date()), saving)
      .then((r) => !stale && setReport(r))
      .catch((e) => fail(e, texts().spend.failed));
    return () => {
      stale = true;
    };
  }, [period, saving, spent, prices, fail]);

  return (
    <main className="shell">
      <header className="top">
        <h1>{t.sidebar.spend}</h1>
        <span className="meta">{t.spend.subtitle}</span>
      </header>
      <div className="row" style={{ flex: "none", flexWrap: "wrap", gap: 6, padding: "10px 24px", borderBottom: "1px solid var(--line)" }}>
        {MODES.map(([value, label]) => (
          <button key={label} className={`opt ${saving === value ? "on" : ""}`} aria-pressed={saving === value} onClick={() => setSaving(value)}>{t.spend.modes[label]}</button>
        ))}
        <span style={{ marginLeft: "auto" }} />
        {PERIODS.map((id) => (
          <button key={id} className={`opt ${period === id ? "on" : ""}`} aria-pressed={period === id} onClick={() => setPeriod(id)}>{t.spend.periods[id]}</button>
        ))}
      </div>
      <div style={{ flex: 1, overflow: "auto", padding: "20px 24px" }}>
        {/* The plan's numbers don't follow the filters above. */}
        <PlanLimits />
        {report && !report.tasks.length && (
          <div className="empty" style={{ border: 0 }}>
            <Filo pose="idle" scale={2} />
            <span>{t.spend.empty}</span>
          </div>
        )}
        {!!report?.tasks.length && (
          <div style={{ maxWidth: 760, display: "flex", flexDirection: "column", gap: 28 }}>
            <div>
              <div style={{ fontSize: 28, fontWeight: 600, letterSpacing: "-.02em" }}>{estimate(report.total)}</div>
              <span className="meta">{t.spend.summary(report.tasks.length, money(report.total.usd / report.tasks.length))} · {compact(totalTokens(report.total.tokens))} tokens · {breakdown(report.total.tokens)}</span>
            </div>
            <Group title={t.sidebar.projects}>
              {report.projects.map((p) => <Line key={p.name} name={baseName(p.name)} title={p.name} sum={p} />)}
            </Group>
            {report.bots.length > 0 && (
              <Group title={t.sidebar.bots}>
                {report.bots.map((b) => <Line key={b.name} name={b.name} sum={b} />)}
              </Group>
            )}
            <Group title={t.settings.groups.tasks}>
              {report.tasks.map((task) => (
                <Line
                  key={task.id}
                  name={task.title || t.common.untitled}
                  detail={`${task.who} · ${baseName(task.project)}${task.saving ? ` · ${t.spend.saving}` : ""}${task.archived ? ` · ${t.spend.archived}` : ""}${task.team ? ` · ${t.spend.withWorkers(estimate(task.team))}` : ""}`}
                  sum={task}
                  onClick={task.archived ? undefined : () => open({ name: "agent", id: task.id })}
                />
              ))}
            </Group>
          </div>
        )}
      </div>
    </main>
  );
}

function Group({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      <h2 style={{ fontSize: 16 }}>{title}</h2>
      {children}
    </section>
  );
}

function Line({ name, title, detail, sum, onClick }: { name: string; title?: string; detail?: string; sum: Sum; onClick?: () => void }) {
  const content = (
    <>
      <span style={{ minWidth: 0, flex: 1, display: "flex", flexDirection: "column" }}>
        <span className="ell">{name}</span>
        {detail && <span className="meta ell">{detail}</span>}
      </span>
      <span className="meta" title={breakdown(sum.tokens)}>{compact(totalTokens(sum.tokens))} tokens</span>
      <span className="mono" style={{ width: 150, textAlign: "right", fontSize: 13 }}>{estimate(sum)}</span>
    </>
  );
  return onClick ? (
    <button className="botcard" title={title} onClick={onClick}>{content}</button>
  ) : (
    <div className="botcard" title={title} style={{ borderStyle: "solid", borderWidth: 1 }}>{content}</div>
  );
}
