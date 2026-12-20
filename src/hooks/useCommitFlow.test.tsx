// @vitest-environment jsdom
/**
 * Testes de interação do fluxo de commit: cliques repetidos, respostas fora de ordem, revisão
 * desatualizada e troca de repositório com uma operação em andamento. O Git real é exercitado
 * nos testes Rust; aqui o serviço de IPC é a fronteira simulada.
 */
import { act } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { deferred, renderHook } from "../test/renderHook";
import { gitService } from "../services/gitService";
import type { CommitResult, CommitReview, FileEntry, RepositoryStatus } from "../types/git";
import { useCommitFlow } from "./useCommitFlow";
import type { RunExclusive, StatusState } from "./useRepositoryWorkspace";

vi.mock("../services/gitService", async (importOriginal) => {
  const original = await importOriginal<typeof import("../services/gitService")>();
  return {
    ...original,
    gitService: { ...original.gitService, prepareCommitReview: vi.fn(), createCommit: vi.fn() },
  };
});

const prepareReview = vi.mocked(gitService.prepareCommitReview);
const createCommit = vi.mocked(gitService.createCommit);

const REPO = "/repo";

const file: FileEntry = {
  path: "a.txt",
  origPath: null,
  index: null,
  worktree: "modified",
  untracked: false,
  conflicted: false,
  conflictCode: null,
  submodule: false,
};

function statusAt(updatedAt: number): StatusState {
  const data: RepositoryStatus = {
    repoPath: REPO,
    branch: { name: "main", detached: false, unborn: false, headOid: "h1", upstream: null, ahead: null, behind: null },
    files: [file],
    summary: { total: 1, staged: 0, unstaged: 1, untracked: 0, conflicted: 0 },
    isClean: false,
    operation: null,
  };
  return { data, loading: false, error: null, updatedAt };
}

function reviewWith(fingerprint: string): CommitReview {
  return {
    repoPath: REPO,
    branch: "main",
    headOid: "h1",
    files: [{ path: "a.txt", origPath: null, untracked: false, hasStaged: false, hasUnstaged: true, diffTarget: "head" }],
    preservedStaged: [],
    fingerprint,
  };
}

const commitResult: CommitResult = {
  repoPath: REPO,
  branch: "main",
  oid: "c".repeat(40),
  shortOid: "ccccccc",
  subject: "Mensagem válida",
  files: [],
  summary: null,
};

const runExclusive: RunExclusive = async (_label, job) => {
  try {
    return { ok: true, value: await job() };
  } catch (error) {
    const { errorFrom } = await import("../services/gitService");
    return { ok: false, error: errorFrom(error) };
  }
};

interface Props {
  repoPath: string | null;
  status: StatusState;
}

function setup() {
  const refresh = vi.fn();
  const hook = renderHook(
    ({ repoPath, status }: Props) => useCommitFlow({ repoPath, status, runExclusive, refresh }),
    { repoPath: REPO, status: statusAt(1) },
  );
  return { ...hook, refresh };
}

/** Seleciona `a.txt`, abre a revisão (já respondida com `fingerprint`), confirma e escreve a mensagem. */
async function reachSubmittable(h: ReturnType<typeof setup>, fingerprint = "fp-1") {
  prepareReview.mockResolvedValueOnce(reviewWith(fingerprint));
  act(() => h.result.current.toggle("a.txt"));
  await act(async () => {
    h.result.current.startReview();
  });
  act(() => h.result.current.setConfirmed(true));
  act(() => h.result.current.changeMessage("Mensagem válida"));
  expect(h.result.current.canSubmit).toBe(true);
}

describe("useCommitFlow", () => {
  beforeEach(() => {
    prepareReview.mockReset();
    createCommit.mockReset();
  });

  it("dois envios no mesmo instante criam um único commit", async () => {
    const h = setup();
    await reachSubmittable(h);
    const pending = deferred<CommitResult>();
    createCommit.mockReturnValueOnce(pending.promise);

    // As duas chamadas usam o mesmo `submit` e o mesmo estado ainda "habilitado":
    // só a trava interna impede a segunda.
    await act(async () => {
      void h.result.current.submit();
      void h.result.current.submit();
    });
    expect(createCommit).toHaveBeenCalledTimes(1);
    expect(h.result.current.committing).toBe(true);

    await act(async () => pending.resolve(commitResult));
    expect(h.result.current.result?.oid).toBe(commitResult.oid);
    expect(h.result.current.selected.size).toBe(0);
    expect(h.result.current.message).toBe("");
    expect(h.refresh).toHaveBeenCalled();
  });

  it("não envia sem confirmação explícita nem com mensagem inválida", async () => {
    const h = setup();
    prepareReview.mockResolvedValueOnce(reviewWith("fp-1"));
    act(() => h.result.current.toggle("a.txt"));
    await act(async () => {
      h.result.current.startReview();
    });
    act(() => h.result.current.changeMessage("Mensagem válida"));
    await act(async () => {
      await h.result.current.submit();
    });
    expect(createCommit).not.toHaveBeenCalled();

    act(() => h.result.current.setConfirmed(true));
    act(() => h.result.current.changeMessage("   "));
    await act(async () => {
      await h.result.current.submit();
    });
    expect(createCommit).not.toHaveBeenCalled();
  });

  it("uma revisão antiga que chega depois da mais nova é descartada", async () => {
    const h = setup();
    const first = deferred<CommitReview>();
    const second = deferred<CommitReview>();
    prepareReview.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);

    act(() => h.result.current.toggle("a.txt"));
    await act(async () => {
      h.result.current.startReview();
    });
    // O status é atualizado durante a revisão: a revisão é refeita.
    h.rerender({ repoPath: REPO, status: statusAt(2) });
    expect(prepareReview).toHaveBeenCalledTimes(2);

    await act(async () => second.resolve(reviewWith("fp-NOVO")));
    await act(async () => first.resolve(reviewWith("fp-ANTIGO")));

    expect(h.result.current.review.data?.fingerprint).toBe("fp-NOVO");
  });

  it("revisão desatualizada preserva seleção e mensagem, derruba a confirmação e refaz a revisão", async () => {
    const h = setup();
    await reachSubmittable(h, "fp-1");
    createCommit.mockRejectedValueOnce({ code: "STALE_REVIEW", message: "O repositório mudou desde a revisão." });
    prepareReview.mockResolvedValueOnce(reviewWith("fp-2"));

    await act(async () => {
      await h.result.current.submit();
    });

    expect(h.result.current.result).toBeNull();
    expect(h.result.current.confirmed).toBe(false);
    expect(h.result.current.canSubmit).toBe(false);
    // O usuário é avisado de que algo mudou e precisa revisar de novo.
    expect(h.result.current.notice).toMatch(/mudou/);
    expect(h.result.current.selected.has("a.txt")).toBe(true);
    expect(h.result.current.message).toBe("Mensagem válida");
    expect(h.result.current.step).toBe("review");
    expect(prepareReview).toHaveBeenCalledTimes(2);
    expect(h.result.current.review.data?.fingerprint).toBe("fp-2");
  });

  it("falha comum mostra o erro real e não descarta o trabalho do usuário", async () => {
    const h = setup();
    await reachSubmittable(h);
    createCommit.mockRejectedValueOnce({ code: "COMMAND_FAILED", message: "O Git recusou o commit." });

    await act(async () => {
      await h.result.current.submit();
    });

    expect(h.result.current.result).toBeNull();
    expect(h.result.current.commitError?.code).toBe("COMMAND_FAILED");
    expect(h.result.current.selected.has("a.txt")).toBe(true);
    expect(h.result.current.message).toBe("Mensagem válida");
    expect(h.result.current.confirmed).toBe(false);
  });

  it("trocar de repositório com um commit em andamento não mostra o resultado no repositório novo", async () => {
    const h = setup();
    await reachSubmittable(h);
    const pending = deferred<CommitResult>();
    createCommit.mockReturnValueOnce(pending.promise);
    await act(async () => {
      void h.result.current.submit();
    });

    h.rerender({ repoPath: "/outro", status: statusAt(3) });
    await act(async () => pending.resolve(commitResult));

    expect(h.result.current.result).toBeNull();
    expect(h.result.current.step).toBe("select");
    expect(h.result.current.selected.size).toBe(0);
    expect(h.result.current.message).toBe("");
  });
});
