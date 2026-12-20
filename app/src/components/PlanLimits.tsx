import { useT } from "../i18n/useT";
import { useNow } from "../lib/useNow";
import { useApp } from "../store/app";
import { clock, elapsed, limitState, PROVIDERS } from "../store/board";

export function PlanLimits() {
  const t = useT();
  const usage = useApp((s) => s.usage);
  const now = useNow(30_000);
  const providers = [...usage].sort((a, b) => a.provider.localeCompare(b.provider));

  return (
    <section style={{ maxWidth: 1120, display: "flex", flexDirection: "column", gap: 6, marginBottom: 28 }}>
      <h2 style={{ fontSize: 16 }}>{t.plan.title}</h2>
      {!providers.length && (
        <span className="meta">{t.plan.empty}</span>
      )}
      {providers.map((u) => {
        const name = PROVIDERS[u.provider];
        const age = elapsed(u.updated_at, now);
        return (
          <div key={u.provider} className="botcard" style={{ borderStyle: "solid", borderWidth: 1, flexDirection: "column", alignItems: "stretch", gap: 8 }}>
            <span className="row">
              <span style={{ fontWeight: 600 }}>{name}</span>
              <span className="meta" style={{ marginLeft: "auto" }}>{t.plan.updated(t.time.ago(age))}</span>
            </span>
            {u.windows.map((w) => {
              const state = limitState(w, now);
              const used = state === "reset" ? 0 : Math.floor(w.used_percent);
              return (
                <div key={w.label} className={`limit ${state}`}>
                  <span style={{ width: 90 }}>{w.label}</span>
                  <span className="bar" role="meter" aria-label={`${name} ${w.label}`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.min(used, 100)}>
                    <span style={{ width: `${Math.min(used, 100)}%` }} />
                  </span>
                  {(state === "near" || state === "reached") && <span className={`chip ${state}`}>{t.plan.chips[state]}</span>}
                  <span className="mono" style={{ width: 44, textAlign: "right", fontSize: 13 }}>{state === "reset" ? "—" : `${used}%`}</span>
                  <span className="meta" style={{ width: 150, textAlign: "right" }}>
                    {w.resets_at === null ? "" : state === "reset" ? t.plan.wasReset(clock(w.resets_at, now)) : t.limits.resets(clock(w.resets_at, now))}
                  </span>
                </div>
              );
            })}
          </div>
        );
      })}
    </section>
  );
}
