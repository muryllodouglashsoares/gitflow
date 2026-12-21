# Contribuindo

## Antes de abrir um Pull Request

```bash
npm install
npm run verify
```

`npm run verify` confere versões, typecheck, testes do frontend, build, rustfmt/clippy e os testes Rust. O CI roda o
mesmo (em Linux e Windows) e precisa estar verde. Os testes Rust usam o Git instalado: precisam de Git no PATH.

## Como trabalhar aqui

- **Inspecione antes de mudar** e reaproveite a estrutura existente. Veja [ARCHITECTURE.md](ARCHITECTURE.md).
- **Mudanças pequenas e justificadas.** Sem refatorações nem dependências novas sem motivo demonstrável.
- **Operação de escrita nova** precisa: ser um comando predefinido (nunca aceitar texto de comando do frontend),
  adquirir a trava do repositório, revalidar o estado antes de executar, devolver o resultado lido do Git e ter
  testes de falha, não só de sucesso.
- **Testes com Git real** (repositórios temporários e remotos bare) para comportamento do Git; mocks só na fronteira
  de IPC do frontend. Um teste novo de proteção deve falhar quando a proteção é removida.
- **Segurança:** não introduza execução arbitrária, shell, nem mecanismo que aceite comandos vindos da interface.
  Veja [SECURITY.md](SECURITY.md).
- **Documente o que não foi validado.** Não declare como feito o que não foi executado.

## Versão e release

O processo está em [docs/DETALHES-POR-FASE.md](docs/DETALHES-POR-FASE.md#fase-7--build-e-distribuição), seção "Fase 7 — Build e distribuição". Toda release precisa de uma seção no `CHANGELOG.md`.
