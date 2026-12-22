import type { Agent } from "../lib/ipc";
import { AgentIcon } from "./AgentIcon";
import { Avatar } from "./Sprite";

/** The bot's avatar or, without a bot, the icon of the agent's tool in the same space. */
export function AgentAvatar({ agent }: { agent: Agent }) {
  if (agent.bot) return <Avatar bot={agent.bot} />;
  return (
    <span style={{ display: "grid", placeItems: "center", width: 32, height: 32, flex: "none" }}>
      <AgentIcon kind={agent.kind} size={24} />
    </span>
  );
}
