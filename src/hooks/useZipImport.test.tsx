// @vitest-environment jsdom
/**
 * Testes de interação da importação de ZIP: inspeção duplicada, resposta de outro repositório,
 * cancelamento, confirmações obrigatórias antes de escrever e falha ao preparar a branch. O Git e
 * a gravação real são exercitados nos testes Rust (`phase4.rs`); aqui o IPC é a fronteira simulada.
 */
import { act } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { pickZipFile } from "../services/folderPicker";
import { gitService } from "../services/gitService";
import { deferred, renderHook } from "../test/renderHook";
import { makeRunExclusive } from "../test/runExclusive";
import type {
  BranchList,
  ImportPlan,
  ImportResult,
  PlanEntry,
  PreparedBranch,
} from "../types/git";
import type { StatusState } from "./useRepositoryWorkspace";
import { useZipImport } from "./useZipImport";

vi.mock("../services/folderPicker", () => ({ pickZipFile: vi.fn() }));
vi.mock("../services/gitService", async (importOriginal) => {
  const original = await importOriginal<typeof import("../services/gitService")>();
  return {
    ...original,
    gitService: {
      ...original.gitService,
      findImportOperation: vi.fn(),
      inspectZip: vi.fn(),
      prepareImportBranch: vi.fn(),
      applyImport: vi.fn(),
    },
  };
});

const pick = vi.mocked(pickZipFile);
const findImportOperation = vi.mocked(gitService.findImportOperation);
const inspectZip = vi.mocked(gitService.inspectZip);
const prepareImportBranch = vi.mocked(gitService.prepareImportBranch);
const applyImport = vi.mocked(gitService.applyImport);

const A = "/repo-a";
const B = "/repo-b";

const status: StatusState = {
  data: {
    repoPath: A,
    branch: { name: "main", detached: false, unborn: false, headOid: "h1", upstream: null, ahead: null, behind: null },
    files: [],
    summary: { total: 0, staged: 0, unstaged: 0, untracked: 0, conflicted: 0 },
    isClean: true,
    operation: null,
  },
  loading: false,
  error: null,
  updatedAt: 1,
};

const branchList: BranchList = {
  repoPath: A,
  current: "main",
  detached: false,
  unborn: false,
  headOid: "h1",
  branches: [{ name: "main", current: true, oid: "a".repeat(40), upstream: null, subject: "base" }],
};

function entryOf(path: string, action: PlanEntry["action"]): PlanEntry {
  return {
    path,
    action,
    size: 10,
    reason: null,
    newSha256: "n".repeat(8),
    oldSha256: action === "replace" ? "o".repeat(8) : null,
    zipIndex: 0,
    zipName: path,
  };
}

function planOf(repoPath: string, planId = "p".repeat(64)): ImportPlan {
  const entries = [entryOf("novo.txt", "add")];
  return {
    planId,
    repoPath,
    baseBranch: "main",
    baseOid: "a".repeat(40),
    zipPath: "/zips/pacote.zip",
    zipSize: 100,
    zipSha256: "z".repeat(64),
    sourcePrefix: "",
    layout: { topLevelDirs: [], hasRootFiles: true, suggestedPrefix: null, directories: [] },
    entries,
    summary: {
      totalEntries: 1,
      directories: 0,
      filesInScope: 1,
      add: 1,
      replace: 0,
      identical: 0,
      blocked: 0,
      ignored: 0,
      bytesToWrite: 10,
      uncompressedBytes: 10,
    },
    blockers: [],
    warnings: [],
    canApply: true,
  };
}

const prepared = (repoPath: string): PreparedBranch => ({
  repoPath,
  workBranch: "importacao/pacote",
  baseBranch: "main",
  baseOid: "a".repeat(40),
});

const applied: ImportResult = {
  opId: "0123456789abcdef",
  state: "applied",
  repoPath: A,
  workBranch: "importacao/pacote",
  applied: [{ path: "novo.txt", action: "add", visibleInGit: true }],
  failure: null,
  notAttempted: [],
  identicalSkipped: 0,
  recovery: null,
};

interface Props {
  repoPath: string | null;
}

function setup() {
  const refresh = vi.fn();
  const runExclusive = makeRunExclusive();
  const hook = renderHook(
    ({ repoPath }: Props) =>
      useZipImport({ repoPath, status, branchList, syncStatus: null, runExclusive, refresh }),
    { repoPath: A },
  );
  return { ...hook, refresh };
}

type Harness = ReturnType<typeof setup>;

async function chooseZip(h: Harness, path = "/zips/pacote.zip") {
  pick.mockResolvedValueOnce(path);
  await act(async () => {
    await h.result.current.chooseZip();
  });
  expect(h.result.current.flow.stage).toBe("selecting");
}

/** Escolhe o ZIP e deixa a inspeção entregar `plan`, chegando à revisão do plano. */
async function reachPlanReview(h: Harness, repoPath = A) {
  await chooseZip(h);
  inspectZip.mockResolvedValueOnce(planOf(repoPath));
  await act(async () => {
    h.result.current.inspect();
  });
  expect(h.result.current.flow.stage).toBe("planReview");
}

describe("useZipImport", () => {
  beforeEach(() => {
    pick.mockReset();
    findImportOperation.mockReset().mockResolvedValue(null);
    inspectZip.mockReset();
    prepareImportBranch.mockReset();
    applyImport.mockReset();
  });

  it("dois pedidos de inspeção no mesmo instante inspecionam o ZIP uma única vez", async () => {
    const h = setup();
    await act(async () => {});
    await chooseZip(h);
    const pending = deferred<ImportPlan>();
    inspectZip.mockReturnValueOnce(pending.promise);

    await act(async () => {
      h.result.current.inspect();
      h.result.current.inspect();
    });
    expect(inspectZip).toHaveBeenCalledTimes(1);

    await act(async () => pending.resolve(planOf(A)));
    expect(h.result.current.flow.stage).toBe("planReview");
  });

  it("trocar de repositório durante a inspeção descarta o plano do repositório anterior", async () => {
    const h = setup();
    await act(async () => {});
    await chooseZip(h);
    const pending = deferred<ImportPlan>();
    inspectZip.mockReturnValueOnce(pending.promise);
    await act(async () => {
      h.result.current.inspect();
    });

    h.rerender({ repoPath: B });
    await act(async () => pending.resolve(planOf(A)));

    expect(h.result.current.flow.plan).toBeNull();
    expect(h.result.current.flow.repoPath).toBe(B);
    expect(h.result.current.flow.stage).toBe("selecting");
  });

  it("cancelar durante a inspeção descarta a resposta que chegar depois", async () => {
    const h = setup();
    await act(async () => {});
    await chooseZip(h);
    const pending = deferred<ImportPlan>();
    inspectZip.mockReturnValueOnce(pending.promise);
    await act(async () => {
      h.result.current.inspect();
    });

    act(() => h.result.current.cancel());
    await act(async () => pending.resolve(planOf(A)));

    expect(h.result.current.flow.plan).toBeNull();
    expect(h.result.current.flow.stage).toBe("cancelled");
  });

  it("ZIP recusado pela inspeção mostra o erro e não oferece importação", async () => {
    const h = setup();
    await act(async () => {});
    await chooseZip(h);
    inspectZip.mockRejectedValueOnce({ code: "OPERATION_BLOCKED", message: "O ZIP está corrompido." });

    await act(async () => {
      h.result.current.inspect();
    });

    expect(h.result.current.flow.stage).toBe("zipInvalid");
    expect(h.result.current.flow.plan).toBeNull();
    await act(async () => {
      await h.result.current.startImport();
    });
    expect(prepareImportBranch).not.toHaveBeenCalled();
  });

  it("não grava nada sem a confirmação do plano; depois dela cria a branch e importa uma vez", async () => {
    const h = setup();
    await act(async () => {});
    await reachPlanReview(h);

    // Sem confirmar o plano: há pendências e nada é executado.
    expect(h.result.current.problems.length).toBeGreaterThan(0);
    await act(async () => {
      await h.result.current.startImport();
    });
    expect(prepareImportBranch).not.toHaveBeenCalled();
    expect(applyImport).not.toHaveBeenCalled();

    act(() => h.result.current.setPlanAck(true));
    expect(h.result.current.problems).toEqual([]);
    const pendingPrepare = deferred<PreparedBranch>();
    prepareImportBranch.mockReturnValueOnce(pendingPrepare.promise);
    applyImport.mockResolvedValueOnce(applied);

    // Dois cliques no mesmo instante: só um fluxo começa.
    await act(async () => {
      void h.result.current.startImport();
      void h.result.current.startImport();
    });
    expect(prepareImportBranch).toHaveBeenCalledTimes(1);

    await act(async () => pendingPrepare.resolve(prepared(A)));
    expect(applyImport).toHaveBeenCalledTimes(1);
    expect(applyImport).toHaveBeenCalledWith(
      expect.objectContaining({
        repoPath: A,
        planId: "p".repeat(64),
        excludedPaths: [],
        confirmOverwrites: false,
      }),
    );
    expect(h.result.current.flow.stage).toBe("commitReview");
  });

  it("se a branch de trabalho não puder ser criada, nenhum arquivo é importado", async () => {
    const h = setup();
    await act(async () => {});
    await reachPlanReview(h);
    act(() => h.result.current.setPlanAck(true));
    prepareImportBranch.mockRejectedValueOnce({
      code: "OPERATION_BLOCKED",
      message: "Há alterações locais não registradas.",
    });

    await act(async () => {
      await h.result.current.startImport();
    });

    expect(applyImport).not.toHaveBeenCalled();
    expect(h.result.current.flow.stage).toBe("failed");
    expect(h.result.current.flow.failure?.error.code).toBe("OPERATION_BLOCKED");
    expect(h.result.current.flow.failure?.at).toBe("creatingBranch");
  });

  it("trocar de repositório com a importação em andamento não aplica o resultado no novo", async () => {
    const h = setup();
    await act(async () => {});
    await reachPlanReview(h);
    act(() => h.result.current.setPlanAck(true));
    const pendingPrepare = deferred<PreparedBranch>();
    prepareImportBranch.mockReturnValueOnce(pendingPrepare.promise);
    await act(async () => {
      void h.result.current.startImport();
    });

    h.rerender({ repoPath: B });
    await act(async () => pendingPrepare.resolve(prepared(A)));

    expect(applyImport).not.toHaveBeenCalled();
    expect(h.result.current.flow.repoPath).toBe(B);
    expect(h.result.current.flow.stage).toBe("selecting");
  });
});
