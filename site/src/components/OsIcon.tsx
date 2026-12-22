import type { Os } from "../release";

const shapes = {
  mac: (
      <path d="M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701" />
  ),
  windows: (
    <>
      <rect x="2" y="2" width="9.5" height="9.5" rx="0.5" />
      <rect x="12.5" y="2" width="9.5" height="9.5" rx="0.5" />
      <rect x="2" y="12.5" width="9.5" height="9.5" rx="0.5" />
      <rect x="12.5" y="12.5" width="9.5" height="9.5" rx="0.5" />
    </>
  ),
  linux: (
    <>
      <circle cx="12" cy="7" r="4.8" />
      <ellipse cx="12" cy="15" rx="6.6" ry="7.2" />
      <path d="M4.6 21.4c1.4-1.3 3.6-1.3 4.8.5-1.6 1-3.6.9-4.8-.5zm14.8 0c-1.4-1.3-3.6-1.3-4.8.5 1.6 1 3.6.9 4.8-.5z" />
      <g className="fill-[var(--belly,var(--color-text))]">
        <ellipse cx="12" cy="16" rx="3.8" ry="4.9" />
        <circle cx="10.3" cy="6.4" r="1.15" />
        <circle cx="13.7" cy="6.4" r="1.15" />
        <path d="M10.4 8.6h3.2L12 10.4z" />
      </g>
    </>
  ),
};

/** The logo of a system, as on Pier's site. `--belly` is the color behind the penguin. */
export function OsIcon({ os, className = "size-[17px]" }: { os: Os; className?: string }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className={`flex-none fill-current ${className}`}>
      {shapes[os]}
    </svg>
  );
}
