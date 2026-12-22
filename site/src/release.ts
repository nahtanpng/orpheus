import { useEffect, useState } from "react";
import { REPO } from "./links";

export const RELEASES = `${REPO}/releases`;
const LATEST = "https://api.github.com/repos/nahtanpng/orpheus/releases/latest";

export type Os = "linux" | "mac" | "windows";

/** The packages of a release, told apart by how Tauri names their files. */
export const PACKAGES: Record<Os, { label: string; suffix: string }[]> = {
  linux: [
    { label: "AppImage", suffix: "_amd64.AppImage" },
    { label: ".deb", suffix: "_amd64.deb" },
    { label: ".rpm", suffix: ".x86_64.rpm" },
  ],
  mac: [
    { label: "Apple silicon", suffix: "_aarch64.dmg" },
    { label: "Intel", suffix: "_x64.dmg" },
  ],
  windows: [{ label: "Installer (.exe)", suffix: "_x64-setup.exe" }],
};

export const OS_NAMES: Record<Os, string> = { linux: "Linux", mac: "macOS", windows: "Windows" };

export interface Platform {
  os: Os;
  /** A phone or tablet: there is nothing to install there. */
  mobile: boolean;
}

export function detectPlatform(agent: string, touchPoints = 0): Platform {
  // Safari on iPadOS calls itself a Mac: only the touch support gives it away.
  if (/Android|iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && touchPoints > 1)) return { os: "linux", mobile: true };
  if (/Mac/.test(agent)) return { os: "mac", mobile: false };
  return { os: /Windows/.test(agent) ? "windows" : "linux", mobile: false };
}

// No navigator while the page is prerendered.
export const platform: Platform = typeof window === "undefined" ? { os: "linux", mobile: false } : detectPlatform(navigator.userAgent, navigator.maxTouchPoints);

export interface Release {
  version: string;
  assets: { name: string; browser_download_url: string }[];
}

/** The latest published release: `undefined` while asking, `null` if there is none. */
export function useLatestRelease() {
  const [release, setRelease] = useState<Release | null>();
  useEffect(() => {
    fetch(LATEST)
      .then((response) => (response.ok ? response.json() : Promise.reject(response.status)))
      .then((data) => setRelease({ version: data.tag_name, assets: data.assets }))
      // Offline, rate limited or not released yet: the links go to the releases page.
      .catch(() => setRelease(null));
  }, []);
  return release;
}

export const downloadUrl = (release: Release | null | undefined, suffix: string) =>
  release?.assets.find((asset) => asset.name.endsWith(suffix))?.browser_download_url ?? RELEASES;
