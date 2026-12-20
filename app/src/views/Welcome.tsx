import { addProject } from "../components/Sidebar";
import { useT } from "../i18n/useT";
import { Filo } from "../components/Sprite";
import { ToolsStatus } from "../components/ToolsStatus";

export function Welcome() {
  const t = useT();
  return (
    <main style={{ flex: 1, display: "flex", overflow: "auto", padding: 32 }}>
      <div style={{ width: 560, maxWidth: "100%", margin: "auto", display: "flex", flexDirection: "column", alignItems: "center", gap: 28, textAlign: "center" }}>
        <Filo pose="sing" scale={6} />
        <div>
          <h1 style={{ fontSize: 40, fontWeight: 600, letterSpacing: "-.035em", lineHeight: 1.1 }}>{t.welcome.title}</h1>
          <p className="muted" style={{ marginTop: 12, fontSize: 16 }}>
            {t.welcome.text}
          </p>
        </div>
        <div style={{ width: "100%", display: "flex", flexDirection: "column", gap: 16, padding: 20, border: "1px solid var(--line)", borderRadius: 14, background: "var(--s1)" }}>
          {t.welcome.steps.map(([title, text], i) => (
            <div key={title} className="step">
              <span className="stepn" style={i === 0 ? { borderColor: "var(--text)", color: "var(--text)" } : undefined}>{i + 1}</span>
              <div>
                <strong style={{ fontWeight: 600 }}>{title}</strong>
                <div className="muted" style={{ fontSize: 13 }}>{text}</div>
              </div>
            </div>
          ))}
        </div>
        <div style={{ width: "100%", display: "flex", flexDirection: "column", gap: 10, padding: 20, border: "1px solid var(--line)", borderRadius: 14, background: "var(--s1)" }}>
          <strong style={{ fontWeight: 600, textAlign: "left" }}>{t.tools.title}</strong>
          <ToolsStatus />
        </div>
        <button className="btn white" style={{ height: 40, padding: "0 18px" }} onClick={() => void addProject()}>
          {t.welcome.choose}
        </button>
      </div>
    </main>
  );
}
