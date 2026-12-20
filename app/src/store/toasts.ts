export interface Toast {
  id: number;
  text: string;
  /** Errors carry details and don't go away on their own. */
  detail?: string;
  error?: boolean;
  /** How many times the same error came up while this one was showing. */
  count?: number;
  undo?: () => void;
}

/** More errors than this at once only bury the first one. */
export const MAX_ERRORS = 3;

/**
 * The list after `toast` is added. The same error again counts up instead of
 * stacking (a terminal that can't reach its process fails on every key), and the
 * oldest errors go once there are too many. A regular notice replaces the
 * previous one and never hides, or is hidden by, an error.
 */
export function addToast(list: Toast[], toast: Omit<Toast, "id" | "count">, id: number): Toast[] {
  if (!toast.error) return [...list.filter((t) => t.error), { ...toast, id }];
  const same = list.find((t) => t.error && t.text === toast.text && t.detail === toast.detail);
  if (same) return list.map((t) => (t === same ? { ...t, count: (t.count ?? 1) + 1 } : t));
  const notices = list.filter((t) => !t.error);
  const errors = [...list.filter((t) => t.error), { ...toast, id }].slice(-MAX_ERRORS);
  return [...errors, ...notices];
}

/** What went wrong as text a person can read: an `Error` gives its message, not `Error: …`, and an object is not `[object Object]`. */
export function describeError(error: unknown): string {
  let text: string;
  if (error === undefined || error === null) text = "";
  else if (error instanceof Error) text = error.message;
  else if (typeof error === "string") text = error;
  else {
    try {
      text = JSON.stringify(error) ?? String(error);
    } catch {
      text = String(error);
    }
  }
  return text.replace(/^Error:\s*/, "").trim() || "Unknown error";
}
