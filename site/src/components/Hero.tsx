import bg from "../assets/hero/bg.svg";
import filoA from "../assets/hero/filoA.svg";
import filoB from "../assets/hero/filoB.svg";
import note from "../assets/hero/note.svg";
import ring0 from "../assets/hero/ring0.svg";
import ring1 from "../assets/hero/ring1.svg";
import ring2 from "../assets/hero/ring2.svg";
import ring3 from "../assets/hero/ring3.svg";
import ring4 from "../assets/hero/ring4.svg";
import stars1 from "../assets/hero/stars1.svg";
import stars2 from "../assets/hero/stars2.svg";
import stringA from "../assets/hero/stringA.svg";
import stringB from "../assets/hero/stringB.svg";
import type { Copy } from "../i18n";
import { OS_NAMES, type Os, platform } from "../release";
import type { Download } from "../useDownload";
import { REPO } from "../links";
import { DownloadButton } from "./DownloadButton";
import { Button, Rich, WRAP } from "./ui";

const RINGS = [ring0, ring1, ring2, ring3, ring4];

// Position in % of the scene, brightness and animation delay of each note.
const NOTES = [
  [42.78, 37.18, 1, 0],
  [40.00, 21.79, 0.55, 1.6],
  [57.50, 30.77, 0.85, 0.8],
  [61.39, 17.95, 0.45, 2.8],
  [45.28, 10.26, 0.4, 3.6],
  [37.22, 44.87, 0.4, 2.2],
  [54.72, 44.87, 0.7, 4.1],
];

function Layer({ src, className = "", delay }: { src: string; className?: string; delay?: number }) {
  return <img src={src} alt="" className={`hx ${className}`} style={delay ? { animationDelay: `${delay}s` } : undefined} />;
}

function Scene({ label }: { label: string }) {
  return (
    <div role="img" aria-label={label} className="flex w-full justify-center overflow-hidden">
      {/* The height sets the size and the sides are cropped. 21.7vw keeps it full width past 2880px. */}
      <div className="relative aspect-[720/156] h-[max(clamp(300px,43.3vw,624px),21.7vw)] flex-none">
        <Layer src={bg} />
        <Layer src={stars1} className="htw" />
        <Layer src={stars2} className="htw" delay={-1.6} />
        {RINGS.map((ring, i) => (
          <Layer key={ring} src={ring} className="hring" delay={i * 0.3} />
        ))}
        <Layer src={stringA} className="hstr" />
        <Layer src={stringB} className="hbend" />
        <div className="hfilo">
          <Layer src={filoA} className="hsing" />
          <Layer src={filoB} className="hshut" />
        </div>
        {NOTES.map(([x, y, opacity, delay]) => (
          <div key={delay} className="absolute inset-0" style={{ opacity }}>
            <img src={note} alt="" className="hn" style={{ left: `${x}%`, top: `${y}%`, animationDelay: `${delay}s` }} />
          </div>
        ))}
      </div>
    </div>
  );
}

export function Hero({ t, download }: { t: Copy; download: Download }) {
  const others = (Object.keys(OS_NAMES) as Os[]).filter((os) => os !== download.os);
  return (
    <div id="top" className="flex flex-col items-center">
      <Scene label={t.hero.alt} />
      <div className={`${WRAP} flex flex-col items-center gap-6 pt-10 text-center`}>
        <p className="rise flex items-center gap-2.5 rounded-full border border-line bg-s1 py-1.5 pr-3.5 pl-1.5 text-[13px] text-muted">
          <span className="rounded-full bg-text px-2 py-0.5 font-mono text-[11px] text-bg">{t.hero.badge}</span>
          {t.hero.news}
        </p>
        <h1 className="text-[clamp(34px,6.4vw,80px)] leading-none font-bold tracking-[-0.045em] text-balance">
          <span className="rise block [animation-delay:120ms]">{t.hero.line1}</span>
          <span className="rise block [animation-delay:240ms]">
            <Rich>{t.hero.line2}</Rich>
          </span>
        </h1>
        <p className="rise [animation-delay:360ms] max-w-[34em] text-[19px] leading-relaxed text-muted">{t.hero.text}</p>
        <div className="rise flex flex-wrap justify-center gap-3 [animation-delay:460ms]">
          <DownloadButton t={t} download={download} />
          <Button href={REPO} variant="secondary" className="min-h-12">
            {t.hero.github}
          </Button>
        </div>
        <div className="rise flex flex-col gap-2 font-mono text-xs text-faint [animation-delay:560ms]">
          <p>{platform.mobile ? t.hero.mobileNote : t.hero.meta}</p>
          {!platform.mobile && (
            <p className="flex flex-wrap items-center justify-center gap-x-3">
              {t.hero.alsoFor}
              {others.map((os) => (
                <button key={os} type="button" onClick={() => download.setOs(os)} className="min-h-9 text-text underline underline-offset-4">
                  {OS_NAMES[os]}
                </button>
              ))}
            </p>
          )}
        </div>
      </div>
    </div>
  );
}
