import type { AnchorHTMLAttributes, ReactNode } from "react";
import { Reveal } from "./Reveal";

export const WRAP = "mx-auto w-full max-w-[1120px] px-6";

/** Renders `code`, **bold** and *your turn* marks of the copy. `shown` types it out. */
export function Rich({ children, shown }: { children: string; shown?: number }) {
  let left = shown ?? Infinity;
  return children.split(/(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/).map((part, i) => {
    const mark = part.startsWith("**") ? 2 : part.startsWith("*") || part.startsWith("`") ? 1 : 0;
    const text = part.slice(mark, part.length - mark);
    const visible = Math.max(0, Math.min(text.length, left));
    left -= text.length;
    // The hidden rest keeps the bubble from growing while it types.
    const body =
      visible === text.length ? (
        text
      ) : (
        <>
          {text.slice(0, visible)}
          <span className="invisible">{text.slice(visible)}</span>
        </>
      );
    if (part.startsWith("`"))
      return (
        <code key={i} className="font-mono text-[0.92em] text-text">
          {body}
        </code>
      );
    if (mark === 2) return <b key={i}>{body}</b>;
    if (mark === 1)
      return (
        <span key={i} className="text-turn">
          {body}
        </span>
      );
    return <span key={i}>{body}</span>;
  });
}

export function Title({ lines }: { lines: string[] }) {
  return (
    <h2 className="text-[clamp(32px,4.6vw,52px)] leading-[1.05] font-bold tracking-[-0.035em] text-balance">
      {lines.map((line, i) => (
        <span key={i} className="block">
          {line}
        </span>
      ))}
    </h2>
  );
}

export function Section(props: { id: string; eyebrow: string; title: string[]; text?: string; children: ReactNode }) {
  return (
    <section id={props.id} className={`${WRAP} flex flex-col gap-8 pt-28`}>
      <Reveal className="flex flex-col gap-4">
        <p className="font-mono text-xs tracking-[0.16em] text-faint uppercase">{props.eyebrow}</p>
        <Title lines={props.title} />
        {props.text && <p className="max-w-[34em] text-[17px] leading-relaxed text-muted">{props.text}</p>}
      </Reveal>
      {props.children}
    </section>
  );
}

export function Card({ tag, title, text, active }: { tag: string; title: string; text: string; active?: boolean }) {
  return (
    <div
      className={`flex h-full flex-col gap-3 rounded-[14px] border bg-s1 p-6 transition duration-300 hover:-translate-y-1 hover:border-faint ${active ? "border-faint" : "border-line"}`}
    >
      <span className="font-mono text-xs text-faint">{tag}</span>
      <h3 className="text-xl font-semibold tracking-[-0.015em]">{title}</h3>
      <p className="text-[15px] leading-relaxed text-muted">
        <Rich>{text}</Rich>
      </p>
    </div>
  );
}

const variants = {
  primary: "bg-text text-bg hover:bg-white",
  secondary: "border border-line2 bg-s1 text-text hover:bg-s3",
};

export function Button({ variant = "primary", className = "", ...props }: AnchorHTMLAttributes<HTMLAnchorElement> & { variant?: keyof typeof variants }) {
  // A file downloads without leaving the page: a new tab would open empty.
  const external = props.href?.startsWith("http") && !props.href.includes("/releases/download/");
  return (
    <a
      {...props}
      {...(external && { target: "_blank", rel: "noreferrer" })}
      className={`inline-flex min-h-11 items-center justify-center rounded-xl px-5 text-[15px] font-semibold ${variants[variant]} ${className}`}
    />
  );
}
