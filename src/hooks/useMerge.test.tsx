// @vitest-environment jsdom
/**
 * Testes de interação do fluxo de merge: prévia fora de ordem, confirmação derrubada quando o
 * que foi revisado muda, clique repetido durante a execução, falha de revisão desatualizada e
 * troca de repositório com o merge em andamento. O Git real é exercitado nos testes Rust.
 */
import { act } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { deferred, renderHook } from "../test/renderHook";
import { gitService } from "../services/gitService";
import type { BranchList, MergePreview, MergeResult } from "../types/git";
import type { RunExclusive } from "./useRepositoryWorkspace";
import { useMerge } from "./useMerge";

vi.mock("../services/gitService", async (importOriginal) => {
  const original = await importOriginal<typeof import("../services/gitService")>();
  return {
    ...original,
    gitService: { ...original.gitService, previewMerge: vi.fn(), mergeBranches: vi.fn() },
  };
});

const previewMerge = vi.mocked(gitService.previewMerge);
const mergeBranches = vi.mocked(gitService.mergeBranches);

const REPO = "/repo";

const branchList: BranchList = {
  repoPath: REPO,
  current: "main",
  detached: false,
  unborn: false,
  headOid: "h1",
  branches: [
    { name: "main", current: true, oid: "a".repeat(40), upstream: null, subject: "base" },
    { name: "feature", current: false, oid: "b".repeat(40), upstream: null, subject: "nova" },
  ],
};

function previewWith(token: string, over: Partial<MergePreview> = {}): MergePreview {
  return {
    repoPath: REPO,
    source: branchList.branches[1]!,
    target: branchList.branches[0]!,
    targetProtected: false,
    requiredConfirmation: null,
    currentBranch: "main",
    headOid: "h1",
    targetIsCurrent: true,
    relation: "fastForward",
    strategy: "fastForward",
    mergeBase: "a".repeat(40),
    sourceOnly: 1,
    targetOnly: 0,
    sourceCommits: [],
    forecast: { state: "clean", files: [] },
    summary: { total: 0, staged: 0, unstaged: 0, untracked: 0, conflicted: 0 },
    operation: null,
    blockers: [],
    notes: [],
    canExecute: true,
    token,
    ...over,
  };
}

const mergeResult: MergeResult = {
  repoPath: REPO,
  source: "feature",
  target: "main",
  outcome: "fastForward",
  sourceOid: "b".repeat(40),
  headBefore: "a".repeat(40),
  headAfter: "b".repeat(40),
  mergeCommit: false,
  integratedCommits: 1,
  conflicts: [],
  exitCode: 0,
  output: "",
  status: {
    repoPath: REPO,
    branch: { name: "main", detached: false, unborn: false, headOid: "b".repeat(40), upstream: null, ahead: null, behind: null },
    files: [],
    summary: { total: 0, staged: 0, unstaged: 0, untracked: 0, conflicted: 0 },
    isClean: true,
    operation: null,
  },
};

/** Mesma regra do `runExclusive` de `useRepositoryWorkspace`: recusa se outra operação roda. */
function makeRunExclusive(): RunExclusive {
  let running = false;
  return async (_label, job) => {
    if (running) {
      return { ok: false, error: { code: "REPOSITORY_BUSY", message: "Outra operação em andamento." } };
    }
    running = true;
    try {
      return { ok: true, value: await job() };
    } catch (error) {
      const { errorFrom } = await import("../services/gitService");
      return { ok: false, error: errorFrom(error) };
    } finally {
      running = false;
    }
  };
}

interface Props {
  repoPath: string | null;
}

function setup() {
  const onChanged = vi.fn();
  const reloadBranches = vi.fn();
  const runExclusive = makeRunExclusive();
  const hook = renderHook(
    ({ repoPath }: Props) =>
      useMerge({
        repoPath,
        enabled: true,
        refreshToken: 1,
        branchList,
        runExclusive,
        onChanged,
        reloadBranches,
        switchTo: async () => true,
        dismissSwitch: () => undefined,
      }),
    { repoPath: REPO },
  );
  return { ...hook, onChanged, reloadBranches };
}

type Harness = ReturnType<typeof setup>;

/** Escolhe a origem (o destino inicial é a branch atual) e entrega a prévia pedida. */
async function previewReady(h: Harness, token = "tok-1") {
  previewMerge.mockResolvedValueOnce(previewWith(token));
  await act(async () => {
    h.result.current.setSource("feature");
  });
  expect(h.result.current.preview.data?.token).toBe(token);
}

/** Abre a confirmação e a preenche como o usuário faria. */
async function confirmed(h: Harness) {
  act(() => h.result.current.prepare());
  expect(h.result.current.phase).toBe("confirming");
  act(() => h.result.current.setAcknowledged(true));
  expect(h.result.current.ready).toBe(true);
}

describe("useMerge", () => {
  beforeEach(() => {
    previewMerge.mockReset();
    mergeBranches.mockReset();
  });

  it("uma prévia antiga que chega depois da mais nova é descartada", async () => {
    const h = setup();
    const first = deferred<MergePreview>();
    const second = deferred<MergePreview>();
    previewMerge.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);

    await act(async () => {
      h.result.current.setSource("feature");
    });
    expect(previewMerge).toHaveBeenCalledTimes(1);
    // O usuário pede para verificar de novo antes de a primeira resposta chegar.
    act(() => h.result.current.recheck());
    expect(previewMerge).toHaveBeenCalledTimes(2);

    await act(async () => second.resolve(previewWith("tok-NOVO")));
    await act(async () => first.resolve(previewWith("tok-ANTIGO")));

    expect(h.result.current.preview.data?.token).toBe("tok-NOVO");
  });

  it("não executa sem a confirmação completa", async () => {
    const h = setup();
    await previewReady(h);
    act(() => h.result.current.prepare());
    // Falta marcar a ciência.
    await act(async () => {
      await h.result.current.execute();
    });
    expect(mergeBranches).not.toHaveBeenCalled();
    expect(h.result.current.phase).toBe("confirming");
  });

  it("se a prévia muda durante a confirmação, a confirmação é derrubada e nada é executado", async () => {
    const h = setup();
    await previewReady(h, "tok-1");
    await confirmed(h);

    // O repositório mudou: a prévia refeita traz outro token.
    previewMerge.mockResolvedValueOnce(previewWith("tok-2"));
    await act(async () => {
      h.result.current.recheck();
    });

    expect(h.result.current.phase).toBe("idle");
    expect(h.result.current.acknowledged).toBe(false);
    expect(h.result.current.notice).toMatch(/mudaram durante a confirmação/);
    await act(async () => {
      await h.result.current.execute();
    });
    expect(mergeBranches).not.toHaveBeenCalled();
  });

  it("um segundo clique durante a execução não dispara outro merge", async () => {
    const h = setup();
    await previewReady(h);
    await confirmed(h);
    const pending = deferred<MergeResult>();
    mergeBranches.mockReturnValueOnce(pending.promise);

    await act(async () => {
      void h.result.current.execute();
    });
    expect(h.result.current.phase).toBe("running");
    await act(async () => {
      await h.result.current.execute();
    });
    expect(mergeBranches).toHaveBeenCalledTimes(1);
    expect(h.result.current.runError).toBeNull();

    await act(async () => pending.resolve(mergeResult));
    expect(h.result.current.phase).toBe("done");
    expect(h.result.current.result?.headAfter).toBe(mergeResult.headAfter);
    expect(h.onChanged).toHaveBeenCalled();
  });

  it("o merge só leva o token revisado e a confirmação explícita", async () => {
    const h = setup();
    await previewReady(h, "tok-revisado");
    await confirmed(h);
    mergeBranches.mockResolvedValueOnce(mergeResult);

    await act(async () => {
      await h.result.current.execute();
    });
    expect(mergeBranches).toHaveBeenCalledWith({
      repoPath: REPO,
      source: "feature",
      target: "main",
      token: "tok-revisado",
      confirmed: true,
      confirmTarget: null,
    });
  });

  it("revisão desatualizada no merge mostra o erro, volta ao início e refaz a prévia", async () => {
    const h = setup();
    await previewReady(h, "tok-1");
    await confirmed(h);
    mergeBranches.mockRejectedValueOnce({ code: "STALE_REVIEW", message: "A prévia ficou desatualizada." });
    previewMerge.mockResolvedValueOnce(previewWith("tok-2"));

    await act(async () => {
      await h.result.current.execute();
    });

    expect(h.result.current.result).toBeNull();
    expect(h.result.current.runError?.code).toBe("STALE_REVIEW");
    expect(h.result.current.phase).toBe("idle");
    expect(h.result.current.acknowledged).toBe(false);
    expect(previewMerge).toHaveBeenCalledTimes(2);
    expect(h.result.current.preview.data?.token).toBe("tok-2");
  });

  it("trocar de repositório com o merge em andamento não aplica o resultado no repositório novo", async () => {
    const h = setup();
    await previewReady(h);
    await confirmed(h);
    const pending = deferred<MergeResult>();
    mergeBranches.mockReturnValueOnce(pending.promise);
    await act(async () => {
      void h.result.current.execute();
    });

    h.rerender({ repoPath: "/outro" });
    await act(async () => pending.resolve(mergeResult));

    expect(h.result.current.result).toBeNull();
    expect(h.result.current.phase).toBe("idle");
    expect(h.result.current.source).toBeNull();
  });
});
