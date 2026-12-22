# Guia do usuário do Orpheus

[English](guide.md) · **Português** · [Voltar ao README](../README.pt-BR.md)

A interface do app é em inglês; por isso, os nomes de botões e telas aparecem aqui como estão nela.

## Recursos

- **Quadro:** Cartões em Your turn (sua vez), Working (trabalhando), Done (pronto) e Idle (parado). Um coordenador e seus workers dividem um cartão, assim como os agentes de uma disputa.
- **Orquestração:** Um canvas com cada agente principal ligado aos que ele iniciou, e o chat deles ao lado.
- **Agentes:** Claude Code, Codex e um terminal comum, cada um na pasta do projeto ou numa worktree do git própria.
- **Terminais de projeto:** Shells na raiz de um projeto, separados das tarefas dele.
- **Revisão:** Um diff com comentários por linha, pull requests, checks e comentários de revisão, e merge.
- **Bots:** Agentes que você define, com instruções e memória próprias, que trocam mensagens.
- **Equipes:** Coordenadores com workers, e disputas entre 2 a 4 agentes.
- **Automações:** Prompts que rodam num horário marcado.
- **Gasto:** Gasto estimado, limites do plano e um modo que economiza tokens.

![Uma tarefa concluída, com o terminal do agente ao lado do diff, com dados fictícios](images/review.png)

## Instalação

Baixe o pacote do seu sistema no [último release](https://github.com/nahtanpng/orpheus/releases/latest); veja [qual arquivo pegar](../README.pt-BR.md#instalação). Você também pode [compilar o Orpheus do código](../README.pt-BR.md#compilar-do-código).

### Primeira abertura

1. **Add a project:** escolha uma pasta com um repositório git.
2. **Create a task:** descreva o que você quer, e o agente começa num branch separado.
3. **Answer when it lights up:** quando um agente precisa de você, a corda da lira fica âmbar.

O Codex pede que você revise os hooks que ainda não viu: escolha confiar neles na primeira vez, ou os estados e as perguntas dele não chegam ao cartão.

Não há bots prontos: crie os seus na tela Bots.

### Atualizações

Instalado a partir de um release, o Orpheus procura uma versão nova quando abre e a cada 6 horas, baixa em segundo plano e mostra “Restart to update” na barra lateral. Nada reinicia até você clicar. Instalado por `.deb` ou `.rpm`, ele pede a sua senha. Uma build do código não se atualiza sozinha: atualize o repositório e compile de novo.

A atualização não para os agentes nem os terminais de projeto. Se ainda houver algum rodando na versão anterior, o Orpheus avisa: quando terminarem, use “Quit and stop agents” na bandeja e abra o app de novo.

## Uso

### Novas tarefas

- Numa tarefa nova, o agente, o modelo, o esforço, o modo e o branch base são listas abaixo do prompt. A worktree parte do branch principal do repositório (o que `origin/HEAD` aponta, senão `main` ou `master`), seja qual for o branch em uso; branches já mesclados, apagados no remoto ou parados há 30 dias ficam em “older branches”. Você pode digitar o nome do branch novo; se deixar vazio, o CLI da própria tarefa o nomeia a partir do prompt (como `fix/login-redirect`, usando o Haiku no Claude Code) e, se isso falhar, o nome é feito das palavras-chave da primeira linha.
- As listas de modelos, na tarefa nova e em Settings, vêm da CLI instalada (`codex debug models`, e um pedido `list_models` ao Claude Code, que não gasta um turno da API), com uma lista embutida para quando não dá para perguntar. Dá para digitar um nome quando a busca não encontra nada.
- "From an issue" preenche o prompt com uma issue aberta do projeto (pelo `gh`), nomeia o branch `issue-<n>-<título>` e faz o pull request fechá-la.
- Arquivos soltos no prompt de uma tarefa nova ou no terminal de um agente viram caminhos escritos ali; uma imagem colada é salva antes em `attachments/`, na pasta de dados. No terminal de um agente, `Ctrl V` cola; um terminal comum deixa essa tecla para o programa que roda nele, então cole com `Ctrl Shift V`. O Claude pode pedir permissão antes de ler um arquivo fora da pasta da tarefa.

### Estados e perguntas

- Os estados dos agentes vêm dos hooks do próprio agente, passados por `--settings` (Claude) ou `-c` (Codex), então a sua configuração de usuário nunca é alterada.
- Os pedidos de permissão e as perguntas do Claude podem ser respondidos no cartão ou na tela do agente, e o diálogo do terminal continua funcionando. Na tela do agente, “Deny with a note…” e “Answer with a note…” devolvem um texto seu.
- Os pedidos de permissão do Codex também podem ser respondidos ali. O Codex só mostra o diálogo dele depois de "Answer in terminal". Terminais comuns só são respondidos no terminal.
- Uma conversa encerrada pode ser retomada pelo cartão.

### A tela do agente

- A tela do agente é o terminal: você escreve no prompt do próprio agente (uma tarefa do Claude também pode ser vista como chat, abaixo). Uma barra lateral à direita tem as abas Info, Diff e PR. Arraste a borda para redimensioná-la (o diff guarda uma largura própria), “Expand” dá ao diff a tela inteira, e numa janela com menos de uns 1100 px a barra abre por cima do terminal. Uma tarefa de terminal comum só tem Info.
- Uma tarefa do Claude tem um alternador "Chat | Terminal", lembrado para todas; o padrão é o terminal. O chat é a mesma sessão: é lido da transcrição do Claude e o que você envia é digitado no terminal, então as respostas chegam inteiras, não palavra por palavra. Cada ferramenta ocupa uma linha (clique para ver a saída), as edições levam à aba Diff, os subagentes abrem à parte, e permissões e perguntas são respondidas ali. Login, confiança na pasta, aprovação de plano, perguntas múltiplas e menus continuam no terminal; o chat avisa quando está esperando lá. Uma mensagem enviada enquanto o Claude trabalha fica na fila do próprio Claude, e Stop (`Esc`) interrompe o turno. Uma tarefa encerrada mantém a conversa inteira, mesmo depois de o daemon reiniciar, e enviar uma mensagem a retoma; abrir a tarefa nunca retoma.
- Para editar na mão, a tarefa tem **Open in editor** (a seta escolhe outro editor; em Settings, Editor você define o comando, como `zed` ou `code -n`) e uma visão **Editor** ao lado de Chat e Terminal. A visão Editor é o VS Code (code-server) rodando no seu computador, na pasta da tarefa; na primeira vez ele é baixado na página Editor das Settings (uns 220 MB, conferido contra um checksum fixo). Ele escuta só em `127.0.0.1`, mantém até 3 tarefas abertas ao mesmo tempo e compartilha configurações e extensões entre elas. O agente e você editam os mesmos arquivos no disco, então o Diff e o pull request veem os dois; enquanto o agente trabalha, a visão Editor avisa e oferece Pause.
- A aba Info mostra a pasta, o branch e o gasto da tarefa, o coordenador, os workers e as mensagens entre bots, além dos arquivos de memória, do contexto em uso, das regras, skills, servidores MCP e hooks que moldam o agente. Ela só os lê, e nunca mostra argumentos, variáveis de ambiente ou cabeçalhos de MCP. Skills, servidores e hooks que vêm de plugins não são listados.

### Terminais de projeto

- O ícone de terminal num projeto da barra lateral, “New terminal” no menu do botão direito dele, ou “New terminal in <projeto>” na busca (`Ctrl K`) abre um shell na raiz do projeto. Um projeto pode ter vários; eles são listados abaixo dele, depois das tarefas.
- Eles não são tarefas: não têm cartão, não contam no limite de agentes e nunca notificam você. Para um terminal numa worktree ou com cartão próprio, crie uma tarefa com o agente Terminal.
- “Close” na tela dele, ou o X na barra lateral, encerra na hora o shell e o que roda nele, sem perguntar. Um shell que termina sai da lista sozinho. Os terminais continuam abertos quando você fecha a janela, mas não quando o daemon para.

### Revisão, pull requests e merge

- Os comentários deixados no diff são enviados ao agente como uma instrução só.
- A aba PR de uma tarefa com worktree lista os checks do pull request e os comentários de revisão não resolvidos, lidos com o `gh`. O que você escolher é enviado como uma instrução só, com o final de cada log do GitHub Actions que falhou, e um agente que já saiu é retomado para recebê-la. Comentários de quem não é colaborador começam desmarcados.
- "Approve and merge" usa `gh pr merge` quando há um pull request aberto. Senão, roda `git merge --no-ff` no branch de onde a worktree foi criada, e aborta o merge se houver conflito.
- Com "Auto-fix CI" ligado (por tarefa, ou para tarefas novas em Settings), o GitHub é consultado a cada 3 minutos (dá para mudar em Settings), e os checks que falharam e os comentários novos de colaboradores vão para o agente quando ele está livre e todos os checks terminaram. Ele para depois de 3 rodadas, ou quando o pull request é mesclado ou fechado. Um agente que já saiu é deixado em paz.

### Coordenadores e disputas

- Um coordenador (“Coordinate” numa tarefa nova) divide a tarefa entre agentes workers com `orpheus worker` e encerra o turno. Cada worker reporta uma vez com `orpheus worker done`, o que acorda o coordenador; um worker que sai, fica calado, espera 10 minutos por uma resposta ou passa 30 minutos sem imprimir nada no meio do turno também o acorda (os dois tempos podem ser mudados em Settings). Os workers usam a pasta dele ou ganham um branch próprio, no máximo 4 ao mesmo tempo (2 economizando tokens).
- Uma disputa dá a mesma tarefa a 2 a 4 agentes (2 economizando tokens), cada um no seu branch `race/`. Escolher um para e arquiva os outros e remove as worktrees deles; os branches ficam.

### A tela Orchestration

- Ela desenha cada coordenador com seus workers, e cada bot com as sessões que abriu ao mandar mensagem para outro bot, da esquerda para a direita. Linha contínua é um worker; tracejada, uma mensagem ou passagem de trabalho. Agentes sem ligação ficam só no quadro.
- Arraste o fundo para se mover e use a roda do mouse para o zoom. Os cartões também podem ser arrastados e ficam onde você os deixar; os botões no canto controlam o zoom, mostram tudo ou devolvem ao lugar os cartões movidos.
- Clique num cartão para abrir o agente numa barra lateral, sem sair do canvas: o chat do Claude, com um botão para o terminal dele, ou o terminal dos outros agentes. Enquanto o terminal aparece ali, ele fica com a largura da barra lateral. `Esc` fecha a barra, menos enquanto você digita.

### Automações

As automações rodam um prompt num horário (de hora em hora, diário, dias úteis, semanal ou cron, no horário do computador), enquanto o daemon estiver de pé. Um comando de verificação opcional pula a execução quando falha. A execução também é pulada enquanto a anterior ainda trabalha ou o limite de agentes foi atingido; uma já concluída é parada para abrir espaço, e o cartão dela pode ser retomado. Uma execução perdida por menos de 30 minutos acontece quando o daemon inicia. Os comandos do `.orpheus.toml` do projeto precisam já ter sido aprovados.

### Gasto e limites

- O gasto é lido das transcrições no fim de cada turno, subagentes incluídos. Os valores são estimativas pelos preços de tabela, que você pode mudar em Settings; uma assinatura não é cobrada por token.
- "Plan limits", na tela Spend, mostra quanto dos limites dos planos do Claude e do Codex foi usado e quando cada janela reinicia, com um aviso a partir de 80% ali e na barra lateral; em 100%, os cartões dos agentes parados dizem quando. Os números são os que os agentes recebem junto das respostas: o Claude Code os entrega a uma status line que o Orpheus configura (planos Pro e Max do claude.ai; a sua continua rodando e é a que aparece), e o Codex os escreve nas transcrições, lidas no fim de cada turno. Nenhuma credencial é lida.
- "Save tokens" (por tarefa, ou como padrão em Settings) escolhe um modelo e um esforço mais baratos, pede respostas curtas e limita as mensagens entre bots. Ligado como padrão, menos agentes podem rodar ao mesmo tempo. A tela Spend pode filtrar para comparar os dois.

## Bots e mensagens

Cada bot fica em `~/.orpheus/bots/<nome>/` (`bot.json`, `SOUL.md`, `MEMORY.md`). Apagar um bot move a pasta dele para `~/.orpheus/deleted-bots/`.

De dentro de um agente:

```sh
orpheus send --to bot:<nome> --type question --subject "..." --body "..."
orpheus send --to bot:<nome> --type handoff --worktree meu-branch --body-file PLAN.md
orpheus ls
```

## Atalhos de teclado

| Teclas | Ação |
|---|---|
| `Ctrl N` | nova tarefa |
| `Ctrl K` | buscar |
| `Alt N` | ir para o agente que espera há mais tempo |
| `Alt B` | quadro |
| `Alt A` | automações |
| `Ctrl Shift B` | mostrar ou esconder a barra lateral do agente |

Eles podem ser mudados em Settings.

## Daemon em segundo plano

- Os agentes rodam num daemon em segundo plano (`orpheus-app daemon`), iniciado pelo app e acessado por `orpheus.sock` na pasta de dados. O log dele é o `daemon.log`, ao lado.
- "Quit" na bandeja, ou fechar a janela, deixa os agentes e os terminais de projeto rodando. "Quit and stop agents" encerra todos eles e o daemon. As notificações só aparecem com o app aberto.

## Configuração

### Onde as coisas ficam

- As worktrees ficam em `~/.orpheus/worktrees/` (configurável em Settings), os bots em `~/.orpheus/bots/`, e o banco de dados e as configurações em `~/.local/share/orpheus/`. No Windows, `~` é a sua pasta de usuário e o banco de dados e as configurações ficam em `%LOCALAPPDATA%\orpheus\`.
- O app está em inglês ou português do Brasil. Ele segue o idioma do sistema até você escolher um em Configurações, Idioma; a bandeja e as notificações seguem a mesma escolha.
- `ORPHEUS_HOME=<pasta>` mantém tudo dentro de uma pasta só.

### Preparação do projeto: `.orpheus.toml`

Um `.orpheus.toml` na raiz do projeto prepara cada worktree nova. Os comandos dele só rodam depois que você os aprova na tela New task, e de novo se mudarem. `setup` roda no terminal da tarefa antes do agente; se falhar, Enter tenta de novo, e `s` seguido de Enter inicia o agente sem ele. `archive` roda antes de a worktree ser removida. Os caminhos em `shared` são ligados por link ao checkout principal e os arquivos em `copy` são copiados, todos eles ignorados pelo git:

```toml
setup = "npm install"
archive = "docker compose down"
shared = ["node_modules"]
copy = [".env"]
```

## Solução de problemas

### O app não abre

Se o Orpheus avisar que o daemon não iniciou, veja o `daemon.log` na pasta de dados.

### Sem ícone na bandeja

Sem a `libayatana-appindicator`, o app roda sem ícone na bandeja. Instale-a e abra o Orpheus de novo.

### Os cartões do Codex não mudam de estado

O Codex só roda os hooks em que você confiou. Confie nos hooks do Orpheus quando ele pedir que você os revise.

## Limitações

- Linux (x86-64) e macOS têm instaladores. No Windows ele roda a partir de uma compilação do código, ainda sem instalador nem atualização automática.
- No Windows o [Git for Windows](https://gitforwindows.org/) é obrigatório: os comandos do projeto rodam no Git Bash dele (use `ORPHEUS_SHELL` para apontar outro `bash.exe`). Ative `git config --global core.longpaths true` se os caminhos das worktrees ficarem longos. Uma pasta compartilhada (`shared` no `.orpheus.toml`) vira um symlink, ou uma junction quando o Windows não permite symlinks, e um arquivo compartilhado vira um symlink ou, se não der, uma cópia.
- Arquivar uma tarefa com worktree para o agente antes no Windows, porque o Windows não apaga uma pasta em que um processo está trabalhando.
- O app de macOS não é assinado pela Apple, então precisa ser liberado à mão na primeira vez.
- Os agentes não sobrevivem a um reinício do computador (as conversas podem ser retomadas).
- Claude Code e Codex são os únicos agentes suportados.
- Não há app para celular.

Veja o [roadmap](../ROADMAP.md) (em inglês).

## Contribuindo

Encontrou um bug ou tem uma ideia? [Abra uma issue](https://github.com/nahtanpng/orpheus/issues/new). Para rodar o Orpheus em desenvolvimento, rodar os testes ou enviar um pull request, veja o [CONTRIBUTING.pt-BR.md](../CONTRIBUTING.pt-BR.md).

## Licença

Copyright © 2026 Nathan Ferreira. Licenciado sob a [Licença MIT](../LICENSE).
