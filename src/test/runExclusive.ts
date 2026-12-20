import { errorFrom } from "../services/gitService";
import type { RunExclusive } from "../hooks/useRepositoryWorkspace";

/**
 * Mesma regra do `runExclusive` de `useRepositoryWorkspace`: recusa (`REPOSITORY_BUSY`) se outra
 * operação ainda está em andamento e converte exceções em `{ ok: false }`. Mantido aqui, em um
 * só lugar, para os testes de hook não divergirem do comportamento real.
 */
export function makeRunExclusive(): RunExclusive {
  let running = false;
  return async (_label, job) => {
    if (running) {
      return { ok: false, error: { code: "REPOSITORY_BUSY", message: "Outra operação em andamento." } };
    }
    running = true;
    try {
      return { ok: true, value: await job() };
    } catch (error) {
      return { ok: false, error: errorFrom(error) };
    } finally {
      running = false;
    }
  };
}
