import { useT } from "../i18n/useT";
import { useNow } from "../lib/useNow";
import { useApp } from "../store/app";
import { clock, limitWarnings, PROVIDERS } from "../store/board";

/** The plan window closest to stopping the agents, from any screen. */
export function LimitChip() {
  const t = useT();
  const usage = useApp((s) => s.usage);
  const now = useNow(30_000);
  const warnings = limitWarnings(usage, now);
  if (!warnings.length) return null;
  const describe = ({ provider, window: w }: (typeof warnings)[number]) =>
    `${PROVIDERS[provider]} ${w.label} ${Math.floor(w.used_percent)}%${w.resets_at === null ? "" : ` · ${t.limits.resets(clock(w.resets_at, now))}`}`;
  const [{ provider, window: w, state }] = warnings;

  return (
    <button className={`limitchip ${state}`} title={warnings.map(describe).join("\n")} onClick={() => useApp.getState().open({ name: "spend" })}>
      <span className="row" style={{ gap: 6 }}>
        <span className="ell">{PROVIDERS[provider]} · {w.label}</span>
        <span style={{ marginLeft: "auto" }}>{Math.floor(w.used_percent)}%</span>
      </span>
      <span className="row meta" style={{ gap: 6 }}>
        <span className="ell">{w.resets_at === null ? t.limits.unknownReset : t.limits.resets(clock(w.resets_at, now))}</span>
        {warnings.length > 1 && <span style={{ marginLeft: "auto" }}>+{warnings.length - 1}</span>}
      </span>
    </button>
  );
}
