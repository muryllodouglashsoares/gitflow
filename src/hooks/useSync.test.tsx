// @vitest-environment jsdom
/**
 * Testes de interação da sincronização: o envio só leva o commit que o usuário revisou, não
 * dispara sem diagnóstico, não duplica com clique repetido e descarta resposta de outro
 * repositório. O Git real é exercitado nos testes Rust.
 */
import { act } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { deferred, renderHook } from "../test/renderHook";
import { makeRunExclusive } from "../test/runExclusive";
import { gitService } from "../services/gitService";
import type { PushResult, SyncStatus, SyncTarget } from "../types/git";
import { useSync } from "./useSync";

vi.mock("../services/gitService", async (importOriginal) => {
  const original = await importOriginal<typeof import("../services/gitService")>();
  return {
    ...original,
    gitService: { ...original.gitService, getSyncStatus: vi.fn(), pushBranch: vi.fn() },
  };
});

const getSyncStatus = vi.mocked(gitService.getSyncStatus);
const pushBranch = vi.mocked(gitService.pushBranch);

const REPO = "/repo";
const TARGET: SyncTarget = { branch: "feature", remote: "origin", remoteBranch: "feature" };

function syncOf(repoPath: string, headOid: string | null, ahead = 1): SyncStatus {
  return {
    repoPath,
    branch: "feature",
    headOid,
    remotes: [{ name: "origin", fetchUrl: null, pushUrl: null }],
    upstream: {
      remote: "origin",
      remoteBranch: "feature",
      display: "origin/feature",
      trackingRef: "refs/remotes/origin/feature",
      trackingRefExists: true,
    },
    state: ahead > 0 ? "ahead" : "synced",
    ahead,
    behind: 0,
    pullStrategy: "merge",
    lastFetchAt: null,
  };
}

function pushResultOf(repoPath: string, sync: SyncStatus): PushResult {
  return { repoPath, target: TARGET, pushedCommits: 1, localOid: "h1", output: "", sync };
}

interface Props {
  repoPath: string | null;
  refreshToken: number;
}

function setup() {
  const onChanged = vi.fn();
  const runExclusive = makeRunExclusive();
  const hook = renderHook(
    ({ repoPath, refreshToken }: Props) => useSync(repoPath, refreshToken, runExclusive, onChanged),
    { repoPath: REPO, refreshToken: 1 },
  );
  return { ...hook, onChanged };
}

describe("useSync", () => {
  beforeEach(() => {
    getSyncStatus.mockReset();
    pushBranch.mockReset();
  });

  it("o envio leva o commit que o usuário revisou no diagnóstico", async () => {
    getSyncStatus.mockResolvedValueOnce(syncOf(REPO, "h-revisado"));
    const h = setup();
    await act(async () => {});
    expect(h.result.current.diagnosis.data?.headOid).toBe("h-revisado");

    pushBranch.mockResolvedValueOnce(pushResultOf(REPO, syncOf(REPO, "h-revisado", 0)));
    await act(async () => {
      h.result.current.push(TARGET, false);
    });

    expect(pushBranch).toHaveBeenCalledWith({
      repoPath: REPO,
      target: TARGET,
      confirmProtectedBranch: false,
      expectedHeadOid: "h-revisado",
    });
    expect(h.result.current.op.phase).toBe("success");
  });

  it("não envia enquanto não houver diagnóstico carregado (falha fechada)", async () => {
    const pending = deferred<SyncStatus>();
    getSyncStatus.mockReturnValueOnce(pending.promise);
    const h = setup();

    await act(async () => {
      h.result.current.push(TARGET, false);
    });
    expect(pushBranch).not.toHaveBeenCalled();
    expect(h.result.current.op.phase).toBe("idle");
  });

  it("envio recusado por revisão desatualizada mostra o erro e atualiza o diagnóstico", async () => {
    getSyncStatus.mockResolvedValueOnce(syncOf(REPO, "h1"));
    const h = setup();
    await act(async () => {});
    pushBranch.mockRejectedValueOnce({
      code: "STALE_REVIEW",
      message: "A branch mudou desde que você revisou o envio.",
    });

    await act(async () => {
      h.result.current.push(TARGET, false);
    });

    expect(h.result.current.op.phase).toBe("failure");
    expect(h.result.current.op.error?.code).toBe("STALE_REVIEW");
    expect(h.onChanged).toHaveBeenCalled();
  });

  it("um segundo clique durante o envio não dispara outro push", async () => {
    getSyncStatus.mockResolvedValueOnce(syncOf(REPO, "h1"));
    const h = setup();
    await act(async () => {});
    const pending = deferred<PushResult>();
    pushBranch.mockReturnValueOnce(pending.promise);

    await act(async () => {
      h.result.current.push(TARGET, false);
    });
    await act(async () => {
      h.result.current.push(TARGET, false);
    });
    expect(pushBranch).toHaveBeenCalledTimes(1);

    await act(async () => pending.resolve(pushResultOf(REPO, syncOf(REPO, "h1", 0))));
    expect(h.result.current.op.phase).toBe("success");
  });

  it("trocar de repositório com um envio em andamento descarta a resposta", async () => {
    getSyncStatus.mockResolvedValueOnce(syncOf(REPO, "h1"));
    const h = setup();
    await act(async () => {});
    const pending = deferred<PushResult>();
    pushBranch.mockReturnValueOnce(pending.promise);
    await act(async () => {
      h.result.current.push(TARGET, false);
    });

    getSyncStatus.mockResolvedValueOnce(syncOf("/outro", "h9", 0));
    h.rerender({ repoPath: "/outro", refreshToken: 1 });
    await act(async () => pending.resolve(pushResultOf(REPO, syncOf(REPO, "h1", 0))));

    expect(h.result.current.op.phase).toBe("idle");
    expect(h.result.current.diagnosis.data?.repoPath).toBe("/outro");
  });

  it("uma resposta de diagnóstico de outro repositório não é aceita", async () => {
    getSyncStatus.mockResolvedValueOnce(syncOf("/nao-e-este", "h1"));
    const h = setup();
    await act(async () => {});

    expect(h.result.current.diagnosis.data).toBeNull();
    expect(h.result.current.diagnosis.error?.code).toBe("FRONTEND");
  });
});
