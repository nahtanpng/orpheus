import { Download } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";

/** Shows up once a new release is downloaded. Agents keep running through it. */
export function UpdateButton() {
  const t = useT();
  const [version, setVersion] = useState<string | null>(null);
  const [installing, setInstalling] = useState(false);

  useEffect(() => {
    const listening = api.onUpdateReady(setVersion);
    // It may have been downloaded before this window was listening.
    void listening.then(() => api.updateReady()).then((ready) => ready && setVersion(ready));
    return () => void listening.then((stop) => stop());
  }, []);

  if (!version) return null;
  return (
    <button
      className="btn"
      style={{ width: "100%", justifyContent: "center", flex: "none" }}
      disabled={installing}
      title={t.update.title(version)}
      onClick={() => {
        setInstalling(true);
        api.installUpdate().catch((e) => {
          setInstalling(false);
          useApp.getState().fail(e, texts().update.failed);
        });
      }}
    >
      <Download size={16} />
      {installing ? t.update.updating : t.update.restart(version)}
    </button>
  );
}
