import { Check, Copy } from "lucide-react";
import { type ComponentProps, isValidElement, memo, useState } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { api } from "../lib/ipc";
import { useApp } from "../store/app";

/** Opens in the browser: following it here would leave the app. */
function Link({ href, children }: ComponentProps<"a">) {
  if (!href || !/^https?:/i.test(href)) return <span>{children}</span>;
  return (
    <button type="button" className="mdlink" title={href} onClick={() => api.openUrl(href).catch((e) => useApp.getState().fail(e))}>
      {children}
    </button>
  );
}

function Code({ children }: ComponentProps<"pre">) {
  const t = useT();
  const [copied, setCopied] = useState(false);
  const code = isValidElement<ComponentProps<"code">>(children) ? children.props : null;
  const language = code?.className?.replace("language-", "") ?? "";
  const text = String(code?.children ?? "").replace(/\n$/, "");
  const copy = () =>
    navigator.clipboard
      .writeText(text)
      .then(() => {
        setCopied(true);
        setTimeout(() => setCopied(false), 1500);
      })
      .catch((e) => useApp.getState().fail(e, texts().common.copyFailed));
  return (
    <div className="codeblock">
      <div className="row">
        <span className="meta">{language}</span>
        <button type="button" className="btn sm ghost" style={{ marginLeft: "auto" }} onClick={copy}>
          {copied ? <Check size={13} /> : <Copy size={13} />}
          {copied ? t.common.copied : t.common.copy}
        </button>
      </div>
      <pre>{text}</pre>
    </div>
  );
}

const COMPONENTS: Components = {
  a: Link,
  pre: Code,
  // Nothing is fetched from where the text says: the address can be opened.
  img: ({ src, alt }) => <Link href={typeof src === "string" ? src : undefined}>{alt || texts().common.image}</Link>,
};

/** What the agent wrote. Raw HTML is left out. */
export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="md">
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={COMPONENTS} skipHtml>
        {text}
      </ReactMarkdown>
    </div>
  );
});
