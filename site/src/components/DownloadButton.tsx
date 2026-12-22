import type { Copy } from "../i18n";
import { OS_NAMES, platform } from "../release";
import type { Download } from "../useDownload";
import { OsIcon } from "./OsIcon";
import { Button } from "./ui";

/** The download button of the visitor's system. A phone gets the link to take to a computer. */
export function DownloadButton({ t, download: { os, copied, copy, href } }: { t: Copy; download: Download }) {
  if (platform.mobile)
    return (
      <button type="button" onClick={copy} className="inline-flex min-h-12 items-center justify-center rounded-xl bg-text px-5 text-[15px] font-semibold text-bg">
        <span aria-live="polite">{copied ? t.hero.copied : t.hero.send}</span>
      </button>
    );
  return (
    <Button href={href(os)} className="min-h-12 gap-2.5">
      <OsIcon os={os} />
      {t.hero.downloadFor} {OS_NAMES[os]}
    </Button>
  );
}
