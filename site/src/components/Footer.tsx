import sleeping from "../../../design/sprites/filo-sleeping.svg";
import type { Copy } from "../i18n";
import { REPO } from "../links";
import type { Download } from "../useDownload";
import { DownloadButton } from "./DownloadButton";
import { Title } from "./ui";

export function Footer({ t, download }: { t: Copy; download: Download }) {
  return (
    <footer className="mt-32 flex flex-col items-center gap-5 border-t border-line px-6 pt-16 pb-10 text-center">
      <div className="relative">
        <img src={sleeping} alt={t.footer.mascot} className="breathe h-[105px] w-[115px] [image-rendering:pixelated]" />
        {[0, 1, 2].map((i) => (
          <span key={i} aria-hidden="true" className="zzz" style={{ animationDelay: `${i}s` }}>
            z
          </span>
        ))}
      </div>
      <Title lines={t.footer.title} />
      <DownloadButton t={t} download={download} />
      <p className="mt-6 text-[13px] text-faint">
        © 2026 Nathan Ferreira · {t.footer.license} ·{" "}
        <a href={REPO} target="_blank" rel="noreferrer" className="text-muted hover:text-text">
          GitHub
        </a>{" "}
        · {t.footer.brands}
      </p>
    </footer>
  );
}
