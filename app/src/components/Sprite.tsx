import party from "../../../design/sprites/filo-party.svg";
import sing from "../../../design/sprites/filo-singing.svg";
import sleep from "../../../design/sprites/filo-sleeping.svg";
import idle from "../../../design/sprites/filo.svg";
import logo from "../../../design/sprites/logo.svg";
import lit from "../../../design/sprites/logo-lit.svg";
import { useApp } from "../store/app";

const files = import.meta.glob<string>("../../../design/sprites/avatars/*.svg", {
  eager: true,
  import: "default",
});
const AVATARS = Object.fromEntries(
  Object.entries(files).map(([path, url]) => [path.split("/").pop()!.replace(".svg", ""), url]),
);
export const avatarUrl = (name: string) => AVATARS[name] ?? AVATARS.agent;
/** Gallery to pick a bot's avatar; "agent" is for agents without a bot. */
export const GALLERY = Object.keys(AVATARS).filter((n) => n !== "agent").sort();

export function AvatarImage({ name, size = 32 }: { name: string; size?: 16 | 32 | 48 | 64 }) {
  return <img alt="" className="px" width={size} height={size} src={AVATARS[name] ?? AVATARS.agent} />;
}

/** The avatar chosen for the bot; without one, a fixed pick derived from the name. */
export function useAvatarName(bot: string | null | undefined): string {
  const chosen = useApp((s) => s.bots.find((b) => b.name === bot)?.avatar);
  return bot ? avatarName({ name: bot, avatar: chosen ?? null }) : "agent";
}

export function avatarName(bot: { name: string; avatar: string | null }): string {
  if (bot.avatar && bot.avatar in AVATARS) return bot.avatar;
  const hash = [...bot.name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7);
  return GALLERY[hash % GALLERY.length];
}

export function Avatar({ bot, size }: { bot: string | null | undefined; size?: 16 | 32 | 48 | 64 }) {
  return <AvatarImage name={useAvatarName(bot)} size={size} />;
}

export const Logo = ({ waiting }: { waiting: boolean }) => (
  <img alt="Orpheus" className="px" width={30} height={32} src={waiting ? lit : logo} />
);

const FILO = { idle, sing, sleep, party };

export function Filo({ pose, scale }: { pose: keyof typeof FILO; scale: 1 | 2 | 3 | 6 }) {
  return <img alt="" className="px" width={23 * scale} height={21 * scale} src={FILO[pose]} />;
}
