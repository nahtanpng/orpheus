import { useEffect, useState } from "react";

// Marks understood by <Rich>: `code`, **bold**, *your turn* (amber).
const en = {
  title: "Orpheus: step in when it's your turn",
  description: "Free, open-source desktop workspace for AI coding agents. Run Claude Code and Codex side by side on Linux, macOS and Windows and see which one is waiting for you.",
  nav: { menu: "Menu", board: "Board", review: "Review", teams: "Teams", faq: "FAQ", install: "Download", lang: "Language" },
  hero: {
    alt: "Pixel art: Filo, a small bird, singing beside a giant lyre under the moon, its middle string lit amber",
    badge: "NEW",
    news: "Read a Claude task as a chat or as its terminal",
    line1: "Let your agents play.",
    line2: "Step in when it's *your turn.*",
    text: "Orpheus is a desktop workspace for AI coding agents. Run Claude Code and Codex side by side, each on its own branch, and see at a glance which one is waiting for you.",
    download: "Download",
    downloadFor: "Download for",
    alsoFor: "Also for:",
    send: "Copy the link for your computer",
    copied: "Link copied",
    mobileNote: "Orpheus runs on Linux, macOS and Windows computers.",
    github: "View on GitHub",
    meta: "Free and open source · MIT · Linux, macOS and Windows · early stage",
  },
  board: {
    mascot: "Filo, the Orpheus mascot",
    says: {
      ask: "Hi, I'm Filo. The fox needs a yes from you. Go on, try **Allow**.",
      run: "Off it goes. You can get back to your coffee.",
      done: "Done, and nobody had to watch the terminal.",
      deny: "Fair. The fox will wait for another idea.",
    },
    name: "Board",
    summary: (waiting: number) => `4 agents · ${waiting} waiting for you`,
    restart: "Restart demo",
    note: "Interactive demo with made-up tasks",
    allow: "Allow",
    deny: "Deny",
    columns: { turn: "Your turn", work: "Working", done: "Done", idle: "Idle" },
    fox: {
      title: "Add full-text search to the recipe list",
      ask: "Wants to run a command",
      run: "Installing minisearch…",
      done: "Search works. 12 tests pass.",
      deny: "Waiting for another way to do it.",
    },
    owl: { title: "Cache the forecast for ten minutes", note: "Running cargo test" },
    frog: { title: "Fix the print layout", note: "Ready for review." },
    cat: { title: "Document the command line flags", note: "Waiting for the next instruction." },
  },
  steps: {
    eyebrow: "How it works",
    title: ["One task. One branch.", "One turn at a time."],
    items: [
      ["Describe it", "Write a prompt or start from a GitHub issue. Pick the agent, model, effort and base branch."],
      ["It gets a worktree", "Each task can have its own git worktree, prepared by your project's `.orpheus.toml`."],
      ["It asks, you answer", "Permission requests and questions show up on the card. *Alt N* jumps to whoever has waited longest."],
      ["Review and merge", "Comment on the diff, open the pull request, then approve and merge."],
    ],
  },
  review: {
    eyebrow: "Review",
    title: ["Read the diff.", "Send it back, or ship it."],
    text: "Line comments go to the agent as one instruction. So do failing CI checks and review comments from the pull request.",
    alt: "An Orpheus task: the agent terminal beside the diff, with Request changes, Open pull request and Approve and merge",
  },
  teams: {
    eyebrow: "Teams",
    says: "One agent leads and the others play along. Watch the task go down and come back.",
    title: ["An orchestra,", "not a soloist."],
    text: "Create bots with their own instructions and memory. Let a coordinator split a task between up to 4 workers, or race 2 to 4 agents on the same one.",
    coordinator: ["coordinator", "splits the task, ends its turn"],
    workers: [
      ["worker · api", "own branch or shared folder"],
      ["worker · tests", "reports once when done"],
      ["worker · docs", "a stuck one wakes the lead"],
    ],
    cards: [
      ["race/", "Race, then pick", "Every contender gets its own `race/` branch. Keep the winner; the others are archived and their branches stay."],
      ["orpheus send", "Bots that talk", "From inside an agent, send a question or hand off work to another bot."],
    ],
  },
  features: {
    eyebrow: "The rest of the score",
    title: ["Keeps playing", "when you walk away."],
    cards: [
      ["daemon", "Agents outlive the window", "Close Orpheus and they keep running. Finished conversations can be resumed."],
      ["cron", "Automations", "Schedule prompts hourly, daily, weekly or with cron, with an optional precheck."],
      ["gh", "Auto-fix CI", "New failed checks and collaborator comments go back to the agent, for up to 3 rounds."],
      ["$", "Know what you spend", "Estimated spend per task, bot and project, plus your Claude and Codex plan limits."],
      ["save", "Save tokens", "A cheaper model and effort, shorter answers and fewer bot messages."],
      ["0 files", "Your config stays yours", "Hooks are passed in at launch. Your agent configuration is never touched."],
    ],
  },
  install: {
    eyebrow: "Download",
    says: "That's the tour. Pick your system and we can start playing.",
    title: ["Download it once.", "It updates itself."],
    text: "No account. You only need git, plus Claude Code and/or Codex, already installed.",
    yours: "your system",
    systems: {
      linux: "64-bit. Make the AppImage executable and run it, or install the package of your distribution.",
      mac: "Not signed by Apple yet: the first time, allow it in **System Settings → Privacy & Security → Open Anyway**.",
      windows: "64-bit, with Git for Windows installed. Not signed yet: if SmartScreen blocks it, choose **More info → Run anyway**.",
    },
    latest: "Latest version:",
    pending: "The first release is on its way.",
    updates: "New versions download in the background and install when you restart. Running agents are not stopped.",
    guide: "Read the user guide",
  },
  faq: {
    eyebrow: "FAQ",
    title: ["Before you install."],
    items: [
      ["Is Orpheus free?", "Yes. It is open source under the MIT license."],
      ["Which agents are supported?", "Claude Code and Codex, plus a plain terminal."],
      ["Does it run on macOS or Windows?", "Yes, on Linux, macOS and Windows. On Windows you need Git for Windows installed."],
      ["How do I update?", "You don't have to. Orpheus downloads new versions and installs them when you restart it. A .deb or .rpm install asks for your password."],
      ["What happens when I close the window?", "Agents run in a background daemon and keep working. They do not survive a reboot, but their conversations can be resumed."],
      ["Is there a mobile app?", "Not yet. It is on the roadmap."],
    ],
  },
  footer: {
    mascot: "Filo asleep",
    title: ["Everything quiet?", "Give them a song."],
    license: "MIT License",
    brands: "Agent brands belong to their owners.",
  },
};

export type Copy = typeof en;

// The app's interface is in English, so button names stay as they appear there.
const pt: Copy = {
  title: "Orpheus: entre em cena quando for a sua vez",
  description: "Ambiente gratuito e de código aberto para agentes de IA. Rode o Claude Code e o Codex lado a lado no Linux, macOS e Windows e veja qual espera por você.",
  nav: { menu: "Menu", board: "Quadro", review: "Revisão", teams: "Equipes", faq: "FAQ", install: "Baixar", lang: "Idioma" },
  hero: {
    alt: "Pixel art: Filo, um passarinho, cantando ao lado de uma lira gigante sob a lua, com a corda do meio acesa em âmbar",
    badge: "NOVO",
    news: "Leia uma tarefa do Claude como chat ou como terminal",
    line1: "Deixe os agentes tocarem.",
    line2: "Entre em cena quando for a *sua vez.*",
    text: "O Orpheus é um ambiente de trabalho para agentes de IA que programam. Rode o Claude Code e o Codex lado a lado, cada um no seu branch, e veja num relance qual deles espera por você.",
    download: "Baixar",
    downloadFor: "Baixar para",
    alsoFor: "Também para:",
    send: "Copiar o link para o computador",
    copied: "Link copiado",
    mobileNote: "O Orpheus roda em computadores com Linux, macOS e Windows.",
    github: "Ver no GitHub",
    meta: "Gratuito e de código aberto · MIT · Linux, macOS e Windows · estágio inicial",
  },
  board: {
    mascot: "Filo, o mascote do Orpheus",
    says: {
      ask: "Oi, eu sou o Filo. A raposa precisa de um sim seu. Vai lá, clique em **Allow**.",
      run: "Lá vai ela. Pode voltar para o seu café.",
      done: "Pronto, e ninguém precisou vigiar o terminal.",
      deny: "Justo. A raposa vai esperar outra ideia.",
    },
    name: "Quadro",
    summary: (waiting) => `4 agentes · ${waiting} esperando por você`,
    restart: "Reiniciar demo",
    note: "Demonstração interativa com tarefas fictícias",
    allow: "Allow",
    deny: "Deny",
    columns: { turn: "Sua vez", work: "Trabalhando", done: "Pronto", idle: "Parado" },
    fox: {
      title: "Adicionar busca por texto à lista de receitas",
      ask: "Quer rodar um comando",
      run: "Instalando o minisearch…",
      done: "A busca funciona. 12 testes passam.",
      deny: "Esperando outro jeito de fazer.",
    },
    owl: { title: "Guardar a previsão em cache por dez minutos", note: "Rodando cargo test" },
    frog: { title: "Corrigir o layout de impressão", note: "Pronto para revisão." },
    cat: { title: "Documentar as opções da linha de comando", note: "Esperando a próxima instrução." },
  },
  steps: {
    eyebrow: "Como funciona",
    title: ["Uma tarefa. Um branch.", "Uma vez de cada vez."],
    items: [
      ["Descreva", "Escreva um prompt ou comece de uma issue do GitHub. Escolha o agente, o modelo, o esforço e o branch base."],
      ["Ela ganha uma worktree", "Cada tarefa pode ter a sua worktree do git, preparada pelo `.orpheus.toml` do projeto."],
      ["Ele pergunta, você responde", "Pedidos de permissão e perguntas aparecem no cartão. *Alt N* leva a quem espera há mais tempo."],
      ["Revise e faça o merge", "Comente no diff, abra o pull request, depois aprove e faça o merge."],
    ],
  },
  review: {
    eyebrow: "Revisão",
    title: ["Leia o diff.", "Devolva, ou entregue."],
    text: "Os comentários nas linhas vão para o agente como uma instrução só. Os checks de CI que falharam e os comentários do pull request também.",
    alt: "Uma tarefa no Orpheus: o terminal do agente ao lado do diff, com Request changes, Open pull request e Approve and merge",
  },
  teams: {
    eyebrow: "Equipes",
    says: "Um agente rege e os outros tocam junto. Veja a tarefa descer e voltar.",
    title: ["Uma orquestra,", "não um solista."],
    text: "Crie bots com instruções e memória próprias. Deixe um coordenador dividir a tarefa entre até 4 workers, ou ponha de 2 a 4 agentes para disputar a mesma.",
    coordinator: ["coordenador", "divide a tarefa e encerra o turno"],
    workers: [
      ["worker · api", "branch próprio ou pasta compartilhada"],
      ["worker · testes", "avisa uma vez quando termina"],
      ["worker · docs", "se travar, acorda o coordenador"],
    ],
    cards: [
      ["race/", "Disputem, você escolhe", "Cada competidor ganha o seu branch `race/`. Fique com o vencedor; os outros são arquivados e os branches ficam."],
      ["orpheus send", "Bots que conversam", "De dentro de um agente, envie uma pergunta ou passe o trabalho para outro bot."],
    ],
  },
  features: {
    eyebrow: "O resto da partitura",
    title: ["Continua tocando", "quando você sai."],
    cards: [
      ["daemon", "Os agentes sobrevivem à janela", "Feche o Orpheus e eles continuam rodando. Conversas encerradas podem ser retomadas."],
      ["cron", "Automações", "Agende prompts de hora em hora, por dia, por semana ou com cron, com uma checagem prévia opcional."],
      ["gh", "Auto-fix CI", "Checks que falharam e comentários de colaboradores voltam para o agente, por até 3 rodadas."],
      ["$", "Saiba quanto gasta", "Gasto estimado por tarefa, bot e projeto, mais os limites do seu plano do Claude e do Codex."],
      ["save", "Economize tokens", "Modelo e esforço mais baratos, respostas curtas e menos mensagens entre bots."],
      ["0 arquivos", "Sua configuração continua sua", "Os hooks são passados na inicialização. A configuração do seu agente nunca é alterada."],
    ],
  },
  install: {
    eyebrow: "Download",
    says: "O passeio acabou. Escolha o seu sistema e a gente começa a tocar.",
    title: ["Baixe uma vez.", "Ele se atualiza."],
    text: "Sem conta. Você só precisa do git e do Claude Code e/ou do Codex já instalados.",
    yours: "seu sistema",
    systems: {
      linux: "64 bits. Dê permissão de execução ao AppImage e rode, ou instale o pacote da sua distribuição.",
      mac: "Ainda sem assinatura da Apple: na primeira vez, libere em **Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim**.",
      windows: "64 bits, com o Git for Windows instalado. Ainda sem assinatura: se o SmartScreen bloquear, escolha **Mais informações → Executar assim mesmo**.",
    },
    latest: "Versão mais recente:",
    pending: "O primeiro release está a caminho.",
    updates: "Versões novas são baixadas em segundo plano e instaladas quando você reinicia. Os agentes em execução não são parados.",
    guide: "Ler o guia do usuário",
  },
  faq: {
    eyebrow: "FAQ",
    title: ["Antes de instalar."],
    items: [
      ["O Orpheus é gratuito?", "Sim. É código aberto, sob a licença MIT."],
      ["Quais agentes são suportados?", "Claude Code e Codex, além de um terminal comum."],
      ["Roda no macOS ou no Windows?", "Sim, no Linux, no macOS e no Windows. No Windows você precisa do Git for Windows instalado."],
      ["Como atualizo?", "Não precisa. O Orpheus baixa as versões novas e as instala quando você reinicia. Instalado por .deb ou .rpm, ele pede a sua senha."],
      ["O que acontece quando fecho a janela?", "Os agentes rodam num daemon em segundo plano e continuam trabalhando. Eles não sobrevivem a uma reinicialização do computador, mas as conversas podem ser retomadas."],
      ["Existe app para celular?", "Ainda não. Está no roadmap."],
    ],
  },
  footer: {
    mascot: "Filo dormindo",
    title: ["Tudo quieto?", "Dê a eles uma música."],
    license: "Licença MIT",
    brands: "As marcas dos agentes pertencem aos seus donos.",
  },
};

export type Lang = "en" | "pt";

export const copies: Record<Lang, Copy> = { en, pt };
export const tags: Record<Lang, string> = { en: "en", pt: "pt-BR" };
/** Each language has its own prerendered page, so search engines can list both. */
export const paths: Record<Lang, string> = { en: "/", pt: "/pt/" };
const KEY = "orpheus-lang";

function initialLang(): Lang {
  if (location.pathname.startsWith("/pt")) return "pt";
  const saved = localStorage.getItem(KEY);
  if (saved === "en" || saved === "pt") return saved;
  return navigator.language.toLowerCase().startsWith("pt") ? "pt" : "en";
}

export function useLang(initial?: Lang) {
  const [lang, setLang] = useState<Lang>(() => initial ?? initialLang());
  useEffect(() => {
    document.documentElement.lang = tags[lang];
    document.title = copies[lang].title;
  }, [lang]);
  // Only a choice made here is saved and moves the address, not the visit to a page.
  const choose = (next: Lang) => {
    localStorage.setItem(KEY, next);
    history.replaceState(null, "", paths[next] + location.hash);
    setLang(next);
  };
  return { lang, setLang: choose, t: copies[lang] };
}
