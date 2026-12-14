import { useEffect, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { Filo } from "../components/Sprite";
import { api, type SpendReport, type Sum } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName, breakdown, compact, estimate, money, type Period, periodStart, totalTokens } from "../store/board";

const MODES: [boolean | null, string][] = [[null, "All tasks"], [true, "Saving"], [false, "Normal"]];
const PERIODS: [Period, string][] = [["today", "Today"], ["7d", "7 days"], ["30d", "30 days"], ["all", "All"]];

export function SpendView() {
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
      .catch((e) => fail(e, "Could not add up the spend"));
    return () => {
      stale = true;
    };
  }, [period, saving, spent, prices, fail]);

  return (
    <main className="shell">
      <header className="top">
        <h1>Spend</h1>
        <span className="meta">estimated from list prices</span>
      </header>
      <div className="row" style={{ flex: "none", flexWrap: "wrap", gap: 6, padding: "10px 24px", borderBottom: "1px solid var(--line)" }}>
        <span style={{ marginLeft: "auto" }} />
        {MODES.map(([value, label]) => (
          <button key={label} className={`opt ${saving === value ? "on" : ""}`} aria-pressed={saving === value} onClick={() => setSaving(value)}>{label}</button>
        ))}
        <span style={{ width: 1, height: 20, background: "var(--line)" }} />
        {PERIODS.map(([id, label]) => (
          <button key={id} className={`opt ${period === id ? "on" : ""}`} aria-pressed={period === id} onClick={() => setPeriod(id)}>{label}</button>
        ))}
      </div>
      <div style={{ flex: 1, overflow: "auto", padding: "20px 24px" }}>
        {report && !report.tasks.length && (
          <div className="empty" style={{ border: 0 }}>
            <Filo pose="idle" scale={2} />
            <span>Nothing spent in this period.</span>
          </div>
        )}
        {!!report?.tasks.length && (
          <div style={{ maxWidth: 760, display: "flex", flexDirection: "column", gap: 28 }}>
            <div>
              <div style={{ fontSize: 28, fontWeight: 600, letterSpacing: "-.02em" }}>{estimate(report.total)}</div>
              <span className="meta">{report.tasks.length} {report.tasks.length === 1 ? "task" : "tasks"}, {money(report.total.usd / report.tasks.length)} each on average · {compact(totalTokens(report.total.tokens))} tokens · {breakdown(report.total.tokens)}</span>
            </div>
            <Group title="Projects">
              {report.projects.map((p) => <Line key={p.name} name={baseName(p.name)} title={p.name} sum={p} />)}
            </Group>
            {report.bots.length > 0 && (
              <Group title="Bots">
                {report.bots.map((b) => <Line key={b.name} name={b.name} sum={b} />)}
              </Group>
            )}
            <Group title="Tasks">
              {report.tasks.map((t) => (
                <Line
                  key={t.id}
                  name={t.title || "untitled"}
                  detail={`${t.who} · ${baseName(t.project)}${t.saving ? " · saving" : ""}${t.archived ? " · archived" : ""}`}
                  sum={t}
                  onClick={t.archived ? undefined : () => open({ name: "agent", id: t.id })}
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
