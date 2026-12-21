# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/). As versões seguem
[SemVer](https://semver.org/lang/pt-BR/). Cada release publicada precisa ter aqui uma seção `## [X.Y.Z]`
com conteúdo: o fluxo de release (`.github/workflows/release.yml`) falha sem ela.

## [Unreleased]

### Adicionado
- Fase 7: empacotamento de produção do Windows (instalador NSIS por usuário, sem exigir administrador),
  workflows de CI e de release no GitHub Actions e verificação de consistência de versão
  (`npm run version:check`). Ações do GitHub atualizadas para as versões em Node 24.
- Fase 6: testes de concorrência real, de revisão desatualizada, de processos filhos, de segurança do
  ambiente, de ZIP e de interação dos hooks do frontend; `npm run verify` e `npm run lint:rust`.
- `SECURITY.md` com modelo de ameaça e riscos aceitos.

### Corrigido
- O job Rust do CI em Linux falhava antes de compilar: o `apt-get update` terminava com erro porque o repositório apt
  da Microsoft, presente na imagem do runner, respondia 403. A fonte é removida antes do `update` (o build não a usa).
- Testes Rust falhavam no CI em Windows (5 de ~226): `phase2` criava um arquivo com `*` no nome (inválido no
  Windows) e quatro testes de `phase5` liam `login\r\n` em vez de `login\n`, porque o Git do aplicativo herda o
  `core.autocrlf=true` do Git for Windows. Eram suposições dos testes, não defeitos do aplicativo: os testes agora usam
  um nome válido no Windows e fixam `core.autocrlf=false` no repositório de teste.
- O envio (`push`) pela aba Sincronização enviava também um commit criado depois da revisão. `PushRequest.expectedHeadOid`
  faz o backend recusar (`StaleReview`) se a branch mudou; a importação de ZIP passou a conferir o OID dentro da trava.
- Testes de integração falhavam no Windows: caminhos `\\?\` (de `fs::canonicalize`) comparados com o caminho que o
  aplicativo devolve e passados ao `git clone`, e um nome de arquivo com `*` (proibido no Windows).
- Timeout do Git deixava processos iniciados por ele (hooks, `ssh`, filtros) rodando em segundo plano.
  Agora o Git e a árvore de processos são encerrados.
- O Git do aplicativo podia executar programas definidos por `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n`/
  `GIT_CONFIG_VALUE_n` do ambiente (por exemplo `gpg.program` e `core.sshCommand`). Essas variáveis agora
  são removidas, como já acontecia com `GIT_CONFIG_PARAMETERS`.
- Texto da tela inicial afirmava que o aplicativo "apenas lê informações".

### Segurança
- CSP de produção sem `'unsafe-inline'` em `style-src`.
- Dependência de desenvolvimento `vite` atualizada (RCE no servidor de desenvolvimento; não afetava o
  aplicativo empacotado).

## [0.1.0]

Funcionalidades das fases 1 a 5, ainda sem release publicada:

- Leitura de repositório Git (status, diferenças, branches).
- Branches e commits locais com revisão antes de registrar.
- Sincronização remota: fetch, pull e push, com diagnóstico de upstream.
- Importação controlada de arquivos ZIP, com plano revisável, diário de recuperação e reversão.
- Merge entre branches com prévia somente leitura e proteção da `main`/`master`.# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/). As versões seguem
[SemVer](https://semver.org/lang/pt-BR/). Cada release publicada precisa ter aqui uma seção `## [X.Y.Z]`
com conteúdo: o fluxo de release (`.github/workflows/release.yml`) falha sem ela.

## [Unreleased]

### Adicionado
- Fase 7: empacotamento de produção do Windows (instalador NSIS por usuário, sem exigir administrador),
  workflows de CI e de release no GitHub Actions e verificação de consistência de versão
  (`npm run version:check`). Ações do GitHub atualizadas para as versões em Node 24.
- Fase 6: testes de concorrência real, de revisão desatualizada, de processos filhos, de segurança do
  ambiente, de ZIP e de interação dos hooks do frontend; `npm run verify` e `npm run lint:rust`.
- `SECURITY.md` com modelo de ameaça e riscos aceitos.

### Corrigido
- O envio (`push`) pela aba Sincronização enviava também um commit criado depois da revisão. `PushRequest.expectedHeadOid`
  faz o backend recusar (`StaleReview`) se a branch mudou; a importação de ZIP passou a conferir o OID dentro da trava.
- Testes de integração falhavam no Windows: caminhos `\\?\` (de `fs::canonicalize`) comparados com o caminho que o
  aplicativo devolve e passados ao `git clone`, e um nome de arquivo com `*` (proibido no Windows).
- Timeout do Git deixava processos iniciados por ele (hooks, `ssh`, filtros) rodando em segundo plano.
  Agora o Git e a árvore de processos são encerrados.
- O Git do aplicativo podia executar programas definidos por `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n`/
  `GIT_CONFIG_VALUE_n` do ambiente (por exemplo `gpg.program` e `core.sshCommand`). Essas variáveis agora
  são removidas, como já acontecia com `GIT_CONFIG_PARAMETERS`.
- Texto da tela inicial afirmava que o aplicativo "apenas lê informações".

### Segurança
- CSP de produção sem `'unsafe-inline'` em `style-src`.
- Dependência de desenvolvimento `vite` atualizada (RCE no servidor de desenvolvimento; não afetava o
  aplicativo empacotado).

## [0.1.0]

Funcionalidades das fases 1 a 5, ainda sem release publicada:

- Leitura de repositório Git (status, diferenças, branches).
- Branches e commits locais com revisão antes de registrar.
- Sincronização remota: fetch, pull e push, com diagnóstico de upstream.
- Importação controlada de arquivos ZIP, com plano revisável, diário de recuperação e reversão.
- Merge entre branches com prévia somente leitura e proteção da `main`/`master`.
