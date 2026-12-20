# Segurança

Este documento descreve o que o GitFlow Desktop executa, em que confia e quais riscos são conscientemente aceitos.
Ele reflete o código e os testes da Fase 6; não é uma certificação.

## O que o aplicativo executa

Somente o programa `git`, localizado no sistema, **sem shell** e com argumentos montados pelo backend em
Rust. A interface (React) nunca envia comandos ou argumentos de Git, apenas caminhos, nomes de branch, mensagem
de commit e identificadores. Não há operação que execute código arbitrário informado pelo usuário.

## Fronteiras de confiança

| Origem | Confiança | Tratamento |
|---|---|---|
| Interface (webview) | Não confiável para decidir o que executar | Backend revalida repositório, branches, nomes e revisão em toda operação de escrita; CSP com `default-src 'self'`, `script-src 'self'` e `style-src 'self'` (sem `'unsafe-inline'`; só a CSP de desenvolvimento o permite, por causa do Vite); permissões Tauri listadas comando a comando. |
| Conteúdo de ZIP | Não confiável | Caminhos validados sem tocar o disco (traversal, nomes reservados do Windows, `.git`, `.gitmodules`, colisões por caixa/Unicode), symlinks e entradas protegidas por senha bloqueados, limites de tamanho, quantidade e razão de compressão. Gravação via arquivo temporário com diário de recuperação. |
| Ambiente do processo | Parcialmente confiável | O runner remove `GIT_DIR`, `GIT_WORK_TREE`, `GIT_EXTERNAL_DIFF`, `GIT_CONFIG_PARAMETERS` e `GIT_CONFIG_COUNT`/`KEY_n`/`VALUE_n`, entre outras. Autenticação do usuário (`GIT_SSH_COMMAND`, `GIT_ASKPASS`, agente SSH, Git Credential Manager) é herdada **de propósito**: o aplicativo não armazena credenciais. |
| Repositório aberto (`.git/config`, hooks) | **Confiável, por definição do Git** | Veja "Riscos aceitos". |

## Garantias verificadas por teste

- Operações de escrita são mutuamente exclusivas por repositório (`phase6_concurrency.rs`).
- O envio só leva o commit revisado, conferido dentro da trava (`phase6_push.rs`).
- Commit e merge são recusados quando o repositório muda depois da revisão (`phase2.rs`, `phase5.rs`, `phase6_stale.rs`).
- Credenciais em URLs e cabeçalhos são removidas de mensagens de erro e detalhes (`remote.rs`).
- Leitura nunca executa programas de configuração (`diff.external`, `core.fsmonitor`); `diff` usa `--no-ext-diff --no-textconv`.
- Configuração injetada pelo ambiente não executa programas (`phase6_security.rs`, com controle positivo).
- No timeout, o Git e seus processos filhos são encerrados (`phase6_runner.rs`, Unix).

## Riscos aceitos

- **Repositórios não confiáveis.** O Git executa hooks e programas definidos em `.git/config` do repositório
  (`core.hooksPath`, `core.sshCommand`, filtros, `merge.<driver>.driver`). Isso é comportamento do próprio
  Git e vale para qualquer ferramenta que o use. O aplicativo não neutraliza essa configuração, porque isso
  quebraria configurações legítimas (identidade, credenciais, finais de linha). **Abra apenas repositórios em
  que você confia**, e evite abrir uma pasta baixada que já contenha um diretório `.git` de terceiros.
- **Windows não validado em execução.** O encerramento da árvore de processos no Windows (`taskkill /T`) foi
  compilado, mas não executado.
- **Sem logs.** O backend não grava logs; por isso não há vazamento por esse canal, mas o diagnóstico depende
  dos detalhes devolvidos no erro.
- **Sem assinatura de código** dos binários (Fase 7).

## Reportar uma vulnerabilidade

Relate de forma privada ao mantenedor do repositório (por exemplo, pelos *Security Advisories* do GitHub)
antes de divulgar publicamente, com os passos para reproduzir e a versão afetada.
