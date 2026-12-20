# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/). As versões seguem
[SemVer](https://semver.org/lang/pt-BR/). Cada release publicada precisa ter aqui uma seção `## [X.Y.Z]`
com conteúdo: o fluxo de release (`.github/workflows/release.yml`) falha sem ela.

## [Unreleased]

### Adicionado
- Fase 7: empacotamento de produção do Windows (instalador NSIS por usuário, sem exigir administrador),
  workflows de CI e de release no GitHub Actions e verificação de consistência de versão
  (`npm run version:check`).
- Fase 6: testes de concorrência real, de revisão desatualizada, de processos filhos, de segurança do
  ambiente, de ZIP e de interação dos hooks do frontend; `npm run verify` e `npm run lint:rust`.
- `SECURITY.md` com modelo de ameaça e riscos aceitos.

### Corrigido
- Timeout do Git deixava processos iniciados por ele (hooks, `ssh`, filtros) rodando em segundo plano.
  Agora o Git e a árvore de processos são encerrados.
- O Git do aplicativo podia executar programas definidos por `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n`/
  `GIT_CONFIG_VALUE_n` do ambiente (por exemplo `gpg.program` e `core.sshCommand`). Essas variáveis agora
  são removidas, como já acontecia com `GIT_CONFIG_PARAMETERS`.
- Texto da tela inicial afirmava que o aplicativo "apenas lê informações".

### Segurança
- Dependência de desenvolvimento `vite` atualizada (RCE no servidor de desenvolvimento; não afetava o
  aplicativo empacotado).

## [0.1.0]

Funcionalidades das fases 1 a 5, ainda sem release publicada:

- Leitura de repositório Git (status, diferenças, branches).
- Branches e commits locais com revisão antes de registrar.
- Sincronização remota: fetch, pull e push, com diagnóstico de upstream.
- Importação controlada de arquivos ZIP, com plano revisável, diário de recuperação e reversão.
- Merge entre branches com prévia somente leitura e proteção da `main`/`master`.
