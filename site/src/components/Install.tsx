import type { Copy, Lang } from "../i18n";
import { GUIDE } from "../links";
import { useSeen } from "../motion";
import { downloadUrl, type Os, OS_NAMES, PACKAGES, platform } from "../release";
import type { Download } from "../useDownload";
import { OsIcon } from "./OsIcon";
import { Filo } from "./Filo";
import { Reveal } from "./Reveal";
import { Button, Rich, Section } from "./ui";

export function Install({ t, lang, download: { os: mine, release } }: { t: Copy; lang: Lang; download: Download }) {
  const [ref, seen] = useSeen<HTMLDivElement>();
  const { install } = t;

  return (
    <Section id="install" eyebrow={install.eyebrow} title={install.title} text={install.text}>
      <Filo name={t.board.mascot} text={install.says}>
        <div ref={ref} className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,280px),1fr))] gap-4">
          {(Object.keys(OS_NAMES) as Os[]).map((os, i) => (
            <Reveal key={os} delay={seen ? i * 120 : 0}>
              <div className={`flex h-full flex-col gap-4 rounded-[14px] border bg-s1 p-6 ${os === mine ? "border-faint" : "border-line"}`}>
                <div className="flex items-baseline justify-between gap-3">
                  <h3 className="flex items-center gap-2.5 text-xl font-semibold [--belly:var(--color-s1)]">
                    <OsIcon os={os} className="size-5" />
                    {OS_NAMES[os]}
                  </h3>
                  {os === platform.os && !platform.mobile && <span className="font-mono text-xs text-faint">{install.yours}</span>}
                </div>
                <p className="flex-1 text-[15px] leading-relaxed text-muted">
                  <Rich>{install.systems[os]}</Rich>
                </p>
                <div className="flex flex-wrap gap-2">
                  {PACKAGES[os].map((pack, n) => (
                    <Button key={pack.suffix} href={downloadUrl(release, pack.suffix)} variant={os === mine && n === 0 ? "primary" : "secondary"}>
                      {pack.label}
                    </Button>
                  ))}
                </div>
              </div>
            </Reveal>
          ))}
        </div>
      </Filo>
      <p aria-live="polite" className="text-[17px] leading-relaxed text-muted">
        {release === null ? `${install.pending} ` : release ? `${install.latest} ${release.version}. ` : ""}
        {install.updates}{" "}
        <a href={GUIDE[lang]} target="_blank" rel="noreferrer" className="text-text underline underline-offset-4">
          {install.guide}
        </a>
        .
      </p>
    </Section>
  );
}
