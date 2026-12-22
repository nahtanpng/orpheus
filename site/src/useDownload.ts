import { useState } from "react";
import { downloadUrl, type Os, PACKAGES, platform, useLatestRelease } from "./release";

/** The system picked for download (the visitor's, until they choose another) and the link copy of phones. */
export function useDownload() {
  const [os, setOs] = useState<Os>(platform.os);
  const [copied, setCopied] = useState(false);
  const copy = () => {
    void navigator.clipboard.writeText(location.href.split("#")[0]).then(() => setCopied(true));
  };
  const release = useLatestRelease();
  // The file itself, as on Pier's site. A Mac browser does not tell Apple silicon
  // from Intel, so there the button goes to the section with both.
  const href = (target: Os) => (release && target !== "mac" ? downloadUrl(release, PACKAGES[target][0].suffix) : "#install");
  return { os, setOs, copied, copy, release, href };
}

export type Download = ReturnType<typeof useDownload>;
