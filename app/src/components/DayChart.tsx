import { useT } from "../i18n/useT";
import { money } from "../store/board";

const W = 1000;
const H = 120;

/** Spend per day as bars. The days are UTC days, as the core adds them up. */
export function DayChart({ days }: { days: { day: string; usd: number }[] }) {
  const t = useT();
  if (days.length < 2) return null;
  const max = Math.max(...days.map((d) => d.usd), 0.01);
  const step = W / days.length;
  const bar = Math.max(1, step - Math.min(4, step * 0.25));
  return (
    <section style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      <h2 style={{ fontSize: 16 }}>{t.spend.perDay}</h2>
      <div className="row meta" style={{ justifyContent: "space-between" }}>
        <span>{days[0].day}</span>
        <span>{t.spend.mostInADay(money(max))}</span>
        <span>{days[days.length - 1].day}</span>
      </div>
      <svg role="img" aria-label={t.spend.perDay} viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" style={{ width: "100%", height: H, display: "block", background: "var(--s1)", border: "1px solid var(--line)", borderRadius: 10 }}>
        {days.map((d, i) => {
          const h = d.usd > 0 ? Math.max(2, (d.usd / max) * (H - 8)) : 0;
          return (
            <rect key={d.day} x={i * step + (step - bar) / 2} y={H - 4 - h} width={bar} height={h} rx={1} fill="var(--muted)">
              <title>{`${d.day}: ${money(d.usd)}`}</title>
            </rect>
          );
        })}
      </svg>
      <span className="meta">{t.spend.utcNote}</span>
    </section>
  );
}
