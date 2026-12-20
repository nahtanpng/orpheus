import { SquareTerminal } from "lucide-react";
import claude from "../assets/agents/claude.svg";
import codex from "../assets/agents/codex.svg";
import gemini from "../assets/agents/gemini.svg";
import opencode from "../assets/agents/opencode.svg";
import type { AgentKind } from "../lib/ipc";

const ICONS = { claude, codex, gemini, opencode };

export function AgentIcon({ kind, size = 16 }: { kind: AgentKind | "gemini"; size?: number }) {
  if (kind === "shell") return <SquareTerminal size={size} />;
  return <img alt="" width={size} height={size} style={{ flex: "none" }} src={ICONS[kind]} />;
}
