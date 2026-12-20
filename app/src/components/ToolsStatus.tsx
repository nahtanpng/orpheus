import { Check, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, type Tool } from "../lib/ipc";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";

/** How to get each one; plain text, nothing here opens a link. */
const INSTALL: Record<string, string> = {
  git: "git-scm.com",
  gh: "cli.github.com",
  claude: "npm i -g @anthropic-ai/claude-code",
  codex: "npm i -g @openai/codex",
  opencode: "opencode.ai",
};

/** The programs Orpheus needs, and which of them this machine has. */
export function ToolsStatus() {
  const t = useT();
  const [tools, setTools] = useState<Tool[]>();
  const [busy, setBusy] = useState(false);
  const check = useCallback(() => {
    setBusy(true);
    api
      .checkTools()
      .then(setTools)
      .catch((e) => useApp.getState().fail(e))
      .finally(() => setBusy(false));
  }, []);
  useEffect(check, [check]);

  return (
    <div className="tools" style={{ display: "flex", flexDirection: "column", gap: 8, width: "100%", textAlign: "left" }}>
      {tools?.map((tool) => {
        const ok = tool.found && tool.signed_in !== false;
        return (
          <div key={tool.name} className="row" style={{ gap: 10, alignItems: "flex-start" }}>
            {ok ? <Check size={16} color="var(--done)" aria-label={t.tools.found} /> : <X size={16} color="var(--del)" aria-label={t.tools.missing} />}
            <div style={{ minWidth: 0, flex: 1 }}>
              <span className="mono">{tool.name}</span>{" "}
              <span className="meta">
                {!tool.found ? t.tools.notFound : tool.signed_in === false ? t.tools.notSignedIn : (tool.version ?? t.tools.found)}
              </span>
              {!tool.found && <div className="meta">{t.tools.install(INSTALL[tool.name] ?? tool.name)}</div>}
              {tool.found && tool.signed_in === false && <div className="meta">gh auth login</div>}
            </div>
          </div>
        );
      })}
      <div className="row">
        <span className="meta" style={{ flex: 1 }}>{t.tools.note}</span>
        <button type="button" className="btn sm" disabled={busy} onClick={check}>{t.tools.recheck}</button>
      </div>
    </div>
  );
}
