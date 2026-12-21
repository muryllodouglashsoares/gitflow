# Arquitetura

Visão geral das peças e das decisões que garantem a integridade das operações Git. Os detalhes de cada fase
(fluxos, bloqueios, limitações) estão em [docs/DETALHES-POR-FASE.md](docs/DETALHES-POR-FASE.md); aqui ficam o desenho e o "por quê".

## Componentes

```mermaid
flowchart LR
  UI["Interface React + TypeScript<br/>src/components, src/hooks"] -->|"invoke (comandos nomeados)"| SVC["src/services/gitService.ts<br/>única fronteira com o nativo"]
  SVC --> CMD["src-tauri/src/commands.rs<br/>comandos Tauri finos (spawn_blocking)"]
  CMD --> CORE["src-tauri/git-core (crate gitflow-git)<br/>regras, validações, importação"]
  CORE --> RUN["runner.rs<br/>execução controlada do Git"]
  RUN -->|"sem shell, argumentos separados"| GIT[("git instalado")]
  CORE --> FS[("Sistema de arquivos<br/>ZIP e diário da importação")]
```

- **Interface** só envia caminhos, nomes de branch, mensagem de commit e identificadores. Nunca comandos nem argumentos de Git.
- **`commands.rs`** valida e delega; não contém regra de negócio. Permissões Tauri são listadas comando a comando
  (`src-tauri/capabilities/default.json`).
- **`gitflow-git`** não depende do Tauri, o que permite testá-lo com Git real em repositórios temporários e remotos bare.
- **`runner.rs`** é o único lugar que inicia o Git.

## Uma operação de escrita

```mermaid
sequenceDiagram
  participant U as Usuário
  participant UI as Interface
  participant B as gitflow-git
  participant G as Git
  U->>UI: seleciona o que quer fazer
  UI->>B: pede a revisão (somente leitura)
  B->>G: lê o estado
  B-->>UI: revisão + fingerprint/token do estado visto
  U->>UI: revisa e confirma
  UI->>B: executa (com o fingerprint/token revisado)
  B->>B: adquire a trava do repositório
  B->>G: lê o estado de novo
  alt estado diferente do revisado
    B-->>UI: StaleReview (nada foi alterado)
  else igual
    B->>G: executa a operação predefinida
    B->>G: lê o estado depois
    B-->>UI: resultado real lido do Git
  end
```

## Importação de ZIP: estados do diário

O diário (`import/journal.rs`) é gravado no diretório Git do repositório, então sobrevive a um reinício do aplicativo.

```mermaid
stateDiagram-v2
  [*] --> Applying
  Applying --> Applied: todos os arquivos gravados
  Applying --> Partial: falha no meio
  Applying --> RolledBack: reverter
  Partial --> RolledBack: reverter
  Applied --> RolledBack: reverter
  Applied --> Committed: commit só dos arquivos importados
  Committed --> Finished: encerrar ou enviar (push)
  RolledBack --> Finished: encerrar
  Finished --> [*]
```

Depois de `Committed` o aplicativo **não** desfaz a importação (não reescreve histórico): ele orienta `git revert`.

## Decisões

**1. Git CLI, sem shell, argumentos separados.** O comportamento é o do Git que o usuário já tem (configuração,
credenciais, hooks) e não há interpretação de texto por shell. Custo: depende de o Git estar instalado e de
interpretar a saída dele (por isso `LC_ALL=C`, `--porcelain` e `-z` onde existem). Alternativa descartada:
biblioteca Git embutida, por divergir do comportamento do Git do usuário.

**2. A interface não é a fronteira de confiança.** Confirmações, nomes e planos são revalidados no backend em toda
operação de escrita. Esconder um botão não protege nada. Exemplo: a confirmação específica para `main`/`master` é
exigida no backend (`merge.rs`), não só na tela.

**3. Revisão com identidade do estado (`StaleReview`).** O commit usa um *fingerprint* (conteúdo dos arquivos
selecionados, branch e HEAD), o merge usa um *token* do que foi apresentado e o envio compara o commit revisado
(`expectedHeadOid`). Se algo mudou entre revisar e confirmar,
a operação é recusada sem efeito e o usuário revisa de novo. Provado por testes em `phase2`, `phase5`, `phase6_stale` e `phase6_push`.

**4. Exclusão mútua por repositório, dentro do processo.** `lock.rs` impede duas operações de escrita simultâneas no
mesmo repositório (`RepositoryBusy`). Provado com threads reais em `phase6_concurrency`. **Limite conhecido:** não
protege contra outro processo (outro Git no terminal, outra instância do aplicativo); nesse caso valem os travamentos
do próprio Git (`index.lock`).

**5. Sucesso é o que o Git confirma.** Depois de cada escrita o estado é lido de novo e o resultado devolvido à
interface vem do Git (hashes, saída, estado), nunca de "a função não deu erro". Falha de hook ou de servidor é
reportada como falha (`phase2`, `phase3`, `phase5`).

**6. Ambiente do Git endurecido.** O runner remove variáveis que alterariam o que é executado (`GIT_DIR`,
`GIT_EXTERNAL_DIFF`, `GIT_CONFIG_PARAMETERS`, `GIT_CONFIG_COUNT`/`KEY_n`/`VALUE_n`…), desativa `core.fsmonitor`,
usa timeout e limita a saída. No timeout, o Git **e os processos que ele iniciou** são encerrados
(`phase6_runner`, `phase6_security`). A autenticação do usuário é herdada de propósito.

**7. Importação recuperável.** Cada arquivo é gravado por arquivo temporário; o diário registra o estado; uma falha
no meio deixa a operação em `Partial`, que pode ser revertida. Nada destrutivo acontece sem confirmação explícita, e
o commit inclui apenas os arquivos da importação.

## Fora do desenho (conscientemente)

Resolução visual de conflitos, pull requests, proteção de branches no GitHub e armazenamento de credenciais. Os riscos
aceitos estão em [SECURITY.md](SECURITY.md).
