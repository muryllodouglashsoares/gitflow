# GitFlow Desktop

Aplicativo desktop (Tauri 2 + React + TypeScript + Rust) que opera repositórios Git locais mostrando **o que vai acontecer
antes de cada operação que altera o repositório**. Ele não reimplementa o Git: executa o `git` instalado no computador,
sem shell, e exibe o resultado real lido do próprio Git.

> **Estado do projeto (v0.1.0): funcional em desenvolvimento, ainda sem release publicada.**
> O instalador do Windows está configurado e automatizado, mas **não foi validado em um Windows limpo**; o nome
> "GitFlow Desktop" é provisório. Os limites conhecidos estão listados em [Limitações](#limitações-conhecidas).

<!--
Capturas de tela (adicione antes de divulgar o repositório):
![Alterações e revisão de commit](docs/screenshots/commit-review.png)
![Prévia de merge com previsão de conflitos](docs/screenshots/merge-preview.png)
-->

## A ideia em uma frase

Toda operação de escrita segue o mesmo caminho, e o backend em Rust, não a interface, é quem garante cada etapa:

```mermaid
flowchart LR
  A["1. Revisar<br/>(somente leitura)"] --> B["2. Confirmar"]
  B --> C["3. Backend revalida o estado<br/>dentro da trava do repositório"]
  C --> D{"Igual ao que<br/>foi revisado?"}
  D -- sim --> E["4. Executa uma operação<br/>predefinida do Git"]
  E --> F["5. Lê o resultado no Git<br/>e só então mostra sucesso"]
  D -- não --> G["STALE_REVIEW:<br/>nada é alterado"]
```

Se o repositório mudou entre a revisão e a confirmação (novo commit, troca de branch, arquivo editado), a operação é
recusada sem efeito e o trabalho local é preservado. A interface só envia caminhos, nomes de branch, mensagens e
identificadores; **nunca** comandos ou argumentos de Git.

## O que faz (e o que não faz)

| Área | Faz | Não faz |
| --- | --- | --- |
| Leitura | Valida a pasta; mostra branch, estado, arquivos alterados e diffs. | — |
| Branches e commits | Lista, cria e troca branches; commit **só dos arquivos marcados** (`git commit --only`, nunca `add .`), com revisão do diff exato. | Não usa `stash`, `reset`, `clean` nem `--force` para viabilizar uma troca. |
| Sincronização | Diagnóstico de upstream (sincronizada, adiantada, atrasada, divergente); fetch, pull e push com confirmação do destino exato. | Não faz login, não guarda credenciais, não usa `--force`, não cria upstream. |
| Importação de ZIP | Inspeciona o ZIP **sem extrair**, gera um plano revisável, cria branch própria, grava com backup, permite desfazer e commita só o que foi importado. | Não exclui arquivos; bloqueia o pacote inteiro se qualquer entrada for suspeita. |
| Merge | Prévia somente leitura, previsão de conflitos, confirmação explícita (com o nome da branch digitado para `main`/`master`). | Não resolve conflitos nem cancela merge pela interface; sem pull requests. |

## Garantias e onde estão provadas

As garantias abaixo são cobertas por testes automatizados. Os de integração usam **Git real** (repositórios temporários e
remotos *bare* locais, sem internet). A regra do projeto, registrada em [CONTRIBUTING.md](CONTRIBUTING.md), é que um teste
de proteção precisa falhar quando a proteção é removida.

| Garantia | Teste |
| --- | --- |
| Só os arquivos marcados entram no commit; o que já estava preparado e não foi marcado continua preparado. | `git-core/tests/phase2.rs` |
| Commit é recusado se, depois da revisão, o HEAD avançou, a branch mudou ou o arquivo foi apagado/revertido. | `git-core/tests/phase6_stale.rs` |
| O push envia exatamente o commit revisado; um commit novo ou `--amend` depois da revisão é recusado. | `git-core/tests/phase6_push.rs` |
| Escritas são mutuamente exclusivas por repositório (8 threads disputando: 1 commit, 1 criação de branch, `git fsck` limpo). | `git-core/tests/phase6_concurrency.rs` |
| Merge só executa se a revisão for idêntica à confirmada; `main`/`master` exigem confirmação específica. | `git-core/tests/phase5.rs` |
| ZIP hostil é bloqueado antes de tocar o disco: `..`, caminhos absolutos, nomes reservados do Windows, symlinks, duplicatas, colisões por caixa/Unicode, limites de tamanho e de compressão. | `git-core/tests/phase4.rs` |
| No timeout, o Git **e os processos que ele iniciou** (hooks, `ssh`, filtros) são encerrados. | `git-core/tests/phase6_runner.rs` (Unix) |
| Variáveis de ambiente como `GIT_CONFIG_COUNT` não fazem o Git do aplicativo executar programas (cada teste tem controle positivo, para não passar de forma vazia). | `git-core/tests/phase6_security.rs` (Unix) |
| Credenciais em URLs e cabeçalhos não aparecem em mensagens de erro. | testes unitários em `git-core/src/remote.rs` |

### Defeitos que a própria suíte encontrou e que foram corrigidos

Três defeitos reais apareceram na fase de testes (detalhes no [CHANGELOG](CHANGELOG.md)): o push podia enviar um commit
criado depois da revisão; o timeout deixava processos órfãos; e a configuração injetada pelo ambiente podia executar
programas (`gpg.program`, `core.sshCommand`).

## Reproduza a verificação

Requisitos: Git 2.25+ no PATH, Node.js 20+ e Rust estável (≥ 1.80). No Windows, também Visual Studio Build Tools (C++)
e WebView2. No Linux, as bibliotecas do Tauri listadas em [`ci.yml`](.github/workflows/ci.yml).

```bash
npm ci
npm run verify
```

`verify` encadeia: consistência de versão, `tsc`, testes do frontend (Vitest), build, `rustfmt` + `clippy -D warnings` e
`cargo test` do workspace. É o mesmo conjunto que o [CI](.github/workflows/ci.yml) roda em PRs; os testes Rust rodam em
Linux **e** Windows, e o CI também gera o instalador (sem publicá-lo) e executa `npm audit`.

| Verificação | Resultado registrado |
| --- | --- |
| Versão consistente, `tsc`, Vitest | Executados em 20/12/2026 (Linux, Node 22): **185 testes em 16 arquivos, todos passando**. |
| Testes Rust (Git real; 226 executam no Windows, mais os de processos filhos e ambiente, que são só Unix) | Na primeira execução do CI em Windows (20/12/2026), 221 passaram e 5 falharam por suposições dos próprios testes (nome com `*` e fim de linha CRLF); corrigido, falta confirmar em nova execução (aba Actions). |
| Aplicativo empacotado em Windows limpo | **Não executado.** Checklist de 11 passos em [docs/DETALHES-POR-FASE.md](docs/DETALHES-POR-FASE.md#validação-em-ambiente-limpo-windows). |

## Executar o aplicativo (desenvolvimento)

No Windows, dê duplo clique em [`iniciar.bat`](iniciar.bat): ele verifica (e instala via `winget`, se faltar) Git, Node,
Build Tools, WebView2 e Rust, roda `npm install` e abre o app. Ou, manualmente:

```bash
npm install
npm run tauri:dev      # abre a janela desktop (npm run dev abre só o frontend no navegador)
npm run tauri:build    # gera o instalador NSIS em src-tauri/target/release/bundle/nsis/
```

Para **usuários finais**, ainda não há release. Quando houver, o passo a passo (conferência de SHA-256, aviso do
SmartScreen, Git for Windows como pré-requisito) está em [docs/DETALHES-POR-FASE.md](docs/DETALHES-POR-FASE.md#instalação-usuário-final-windows).

## Limitações conhecidas

- **Aplicativo empacotado não validado no Windows.** A suíte Rust roda no CI em Windows, mas o instalador e a interface
  real não foram executados em uma máquina limpa; o `taskkill /T` do timeout não tem teste no Windows (os testes de
  processos filhos e de ambiente só rodam em Unix).
- **Instalador não assinado** (o SmartScreen avisará) e **sem atualização automática**. O Git for Windows **não** vem
  junto: é dependência de execução (2.38+ habilita a previsão de conflitos no merge).
- **Push exige upstream já configurado**; o aplicativo não o cria. Importação de ZIP tem a mesma restrição para publicar.
- **Sem editor visual de conflitos**, sem botão de abortar merge, sem pull requests, sem cancelamento de operações em
  andamento e sem barra de progresso.
- **Repositórios não confiáveis:** o Git executa hooks e programas definidos no `.git/config` do repositório aberto. Abra
  apenas repositórios em que você confia (modelo de ameaça e riscos aceitos em [SECURITY.md](SECURITY.md)).
- **Lacunas de teste:** não há testes automatizados de interface com a janela real (cliques, foco, seletor nativo de
  arquivos) nem para a camada fina de comandos Tauri (`src-tauri/src/commands.rs`); os hooks `useBranches` e
  `useRepositoryWorkspace` não têm testes de interação. Três testes dependem de hooks reais do Git e podem falhar em
  ambientes que os ignoram.
- A comparação "idêntico × substitui" na importação é byte a byte (CRLF ≠ LF).

Lista completa, por funcionalidade, em [docs/DETALHES-POR-FASE.md](docs/DETALHES-POR-FASE.md).

## Decisões de projeto

- **Crate `gitflow-git` separado do Tauri:** toda a regra de negócio é testável com Git real, sem janela.
- **Falhar fechado:** sem diagnóstico carregado, não envia; sem confirmação no backend, não altera; sem prova de que o HEAD
  avançou, não mostra sucesso.
- **Máquinas de estado e lógica em funções puras no frontend** (`src/lib/*`): bloqueios, descarte de respostas obsoletas
  e cliques repetidos são testados sem DOM.
- **Poucas dependências:** React, `@tauri-apps/api`, plugin de diálogo e Tailwind. O diff usa uma tabela própria.
- **Permissões do Tauri comando a comando** (`capabilities/default.json`) e CSP de produção sem `unsafe-inline`.

## Estrutura

```
src/                  Frontend (components, hooks, lib com a lógica pura, services/gitService.ts = única fronteira com o backend)
src-tauri/
  src/                Comandos Tauri finos (commands.rs)
  git-core/           Crate gitflow-git: runner, status, diff, branches, commit, remote, merge, import/, lock
  git-core/tests/     Testes de integração com Git real, por fase
scripts/              Checagem de versão e notas de release (com testes)
.github/workflows/    CI (Linux e Windows) e release (rascunho + SHA256SUMS)
docs/                 Detalhes por fase, fluxos, bloqueios e roteiros de validação manual
```

## Documentação

| Documento | Conteúdo |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Componentes, fluxo de uma operação de escrita, diário da importação. |
| [SECURITY.md](SECURITY.md) | O que o app executa, fronteiras de confiança, garantias testadas, riscos aceitos. |
| [docs/DETALHES-POR-FASE.md](docs/DETALHES-POR-FASE.md) | Fases 1 a 7: fluxos, erros, limitações e validação manual. |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Como contribuir e o que um PR precisa ter. |
| [CHANGELOG.md](CHANGELOG.md) | Histórico de mudanças. |

## Autor e licença

Projeto pessoal de portfólio de **Muryllo Douglas Henrique Soares**, estudante de Informática no IFPB (Campus
Itaporanga). [GitHub](https://github.com/muryllodouglashsoares) ·
[Portfólio](https://portfolio-c1u.pages.dev) ·
[LinkedIn](https://www.linkedin.com/in/muryllo-douglas-henrique-soares-7a8416416/)

Distribuído sob a licença [MIT](LICENSE).
