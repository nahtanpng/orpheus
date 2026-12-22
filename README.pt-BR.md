<img src="app/src-tauri/icons/icon.png" width="200" height="200" align="right" alt="Logo do Orpheus">

# Orpheus

[![Licença: MIT](https://img.shields.io/github/license/nahtanpng/orpheus)](LICENSE) [![Plataforma: Linux | macOS | Windows](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-informational)](#instalação)

_Entre em cena quando for a sua vez._

O Orpheus é um ambiente de trabalho gratuito e de código aberto para agentes de IA que programam, no Linux, no macOS e no Windows. Cada tarefa roda o Claude Code, o Codex ou um terminal comum, numa worktree do git própria se você quiser. Um quadro kanban mostra quais estão esperando por você, os bots que você cria conversam entre si, e os agentes continuam rodando quando você fecha a janela.

> Em estágio inicial. Linux, macOS e Windows.

[English](README.md) · **Português**

[Baixar](https://github.com/nahtanpng/orpheus/releases/latest) · [Guia do usuário](docs/guide.pt-BR.md) · [Roadmap (em inglês)](ROADMAP.md)

![O quadro do Orpheus com tarefas fictícias nas colunas Your turn, Working, Done e Idle](docs/images/board.png)

A interface do app é em inglês; por isso, os nomes de botões e telas aparecem aqui como estão nela.

## Num relance

- **Veja quem precisa de você:** Os cartões se dividem em Your turn (sua vez), Working (trabalhando), Done (pronto) e Idle (parado). Responda pedidos de permissão e perguntas no próprio cartão, ou vá direto ao agente que espera há mais tempo.
- **Um branch por tarefa:** Dê a cada tarefa a sua worktree do git, preparada pelo `.orpheus.toml` do projeto, e comece de um prompt ou de uma issue do GitHub.
- **Revise e entregue:** Comente no diff, abra um pull request, devolva ao agente os checks que falharam e os comentários da revisão, depois aprove e faça o merge.
- **Chat ou terminal:** Leia uma tarefa do Claude como conversa ou como terminal, na mesma sessão; uma tarefa encerrada mantém o histórico.
- **Agentes que trabalham juntos:** Crie bots com instruções e memória próprias, deixe um coordenador dividir a tarefa entre workers, ou ponha de 2 a 4 agentes para disputar a mesma tarefa.
- **Rode sem ficar olhando:** Agende prompts como automações e deixe o Auto-fix CI mandar as falhas novas para o agente.
- **Saiba quanto gasta:** Gasto estimado por tarefa, bot e projeto, os limites do seu plano do Claude e do Codex, e um modo que economiza tokens.

## Instalação

Baixe o Orpheus do [último release](https://github.com/nahtanpng/orpheus/releases/latest):

| Sistema | Arquivo |
|---|---|
| Linux (x86-64) | `.AppImage`, `.deb` ou `.rpm` |
| macOS, Apple Silicon | `_aarch64.dmg` |
| macOS, Intel | `_x64.dmg` |
| Windows (x64) | `_x64-setup.exe` |

- **AppImage:** dê permissão de execução (`chmod +x Orpheus_*.AppImage`) e rode.
- **macOS:** arraste o Orpheus para Aplicativos. Ele ainda não é assinado pela Apple, então na primeira vez o macOS bloqueia: vá em **Ajustes do Sistema → Privacidade e Segurança** e escolha **Abrir Mesmo Assim**.

- **Windows:** rode o instalador. Ele ainda não é assinado, então o SmartScreen pode bloquear na primeira vez: escolha **Mais informações → Executar assim mesmo**. Você também precisa do [Git for Windows](https://gitforwindows.org/): o Orpheus roda os comandos do projeto (`.orpheus.toml`) no Git Bash dele, e o Claude Code também precisa dele.

O Orpheus se atualiza sozinho: versões novas são baixadas em segundo plano e instaladas quando você reinicia.

Você também precisa do `git` e do [Claude Code](https://docs.claude.com/en/docs/claude-code) e/ou do [Codex](https://github.com/openai/codex) no seu `PATH`. Opcional: [`gh`](https://cli.github.com/) para issues e pull requests e, no Linux, `libayatana-appindicator` para o ícone na bandeja.

### Compilar do código

Você precisa das [dependências de sistema do Tauri](https://tauri.app/start/prerequisites/), de um toolchain Rust stable recente (edição 2024) e do Node.js 22.12 ou mais recente.

No Windows você também precisa do [Git for Windows](https://gitforwindows.org/): o Orpheus roda os comandos do projeto (`.orpheus.toml`) no Git Bash dele, e o Claude Code também precisa dele. O executável fica em `..\target\release\orpheus-app.exe`, e os comandos `npm` acima funcionam no PowerShell.

```sh
git clone https://github.com/nahtanpng/orpheus.git
cd orpheus/app
npm install
npm run tauri build -- --no-bundle
../target/release/orpheus-app
```

Uma build do código não se atualiza sozinha. Veja a configuração inicial, as atualizações e onde os seus dados ficam no [guia de instalação](docs/guide.pt-BR.md#instalação).

## Documentação

- [Recursos](docs/guide.pt-BR.md#recursos)
- [Uso](docs/guide.pt-BR.md#uso)
- [Bots e mensagens](docs/guide.pt-BR.md#bots-e-mensagens)
- [Atalhos de teclado](docs/guide.pt-BR.md#atalhos-de-teclado)
- [Configuração](docs/guide.pt-BR.md#configuração)
- [Solução de problemas](docs/guide.pt-BR.md#solução-de-problemas)
- [Limitações](docs/guide.pt-BR.md#limitações)

## Contribuindo

Quer ajudar a desenvolver o Orpheus? O [guia de contribuição](CONTRIBUTING.pt-BR.md) explica a configuração local, a estrutura do projeto, os testes e os pull requests.

## Suporte

Encontrou um bug ou tem uma ideia? [Abra uma issue](https://github.com/nahtanpng/orpheus/issues/new).

## Licença

Copyright © 2026 Nathan Ferreira. Licenciado sob a [Licença MIT](LICENSE). Os ícones dos agentes vêm do [Lobe Icons](https://github.com/lobehub/lobe-icons), também MIT ([aviso](app/src/assets/agents/LICENSE)); as marcas pertencem aos seus donos.
