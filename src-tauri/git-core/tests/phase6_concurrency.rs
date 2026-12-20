//! Testes da Fase 6: exclusão mútua das operações de escrita por repositório.
//!
//! Dois tipos de prova, ambos com o Git real e remotos bare locais:
//!
//! 1. **Determinística**: com a trava do repositório segurada, TODA operação de escrita precisa
//!    devolver `RepositoryBusy` sem alterar nada. Se alguém remover o `RepoGuard::acquire` de uma
//!    operação, o teste correspondente falha.
//! 2. **Disputa real**: várias threads disparam a mesma operação ao mesmo tempo (liberadas por
//!    uma `Barrier`). As invariantes verificadas não dependem de quem vence: no máximo um efeito
//!    por pedido, só erros esperados, repositório íntegro (`fsck`, sem `index.lock`) e trava
//!    liberada no fim.

use gitflow_git::{
    apply_import, create_branch, create_commit, fetch_remote, finish_import, lock::RepoGuard,
    merge_branches, open_repository, prepare_commit_review, pull_branch, push_branch,
    rollback_import, switch_branch, ApplyImportRequest, CommitRequest, CreateBranchRequest,
    ErrorCode, FetchRequest, Git, ImportOperationRequest, MergeRequest, PullRequest, PushRequest,
    ReviewRequest, SwitchBranchRequest, SyncTarget,
};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::{Arc, Barrier, Once},
    thread,
};
use tempfile::TempDir;

// ----------------------------------------------------------------------------
// Fixtures
// ----------------------------------------------------------------------------

fn isolate_git_config() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    });
}

fn git_cmd(dir: &Path, args: &[&str]) -> std::process::Output {
    isolate_git_config();
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git precisa estar instalado para os testes")
}

fn run_git(dir: &Path, args: &[&str]) {
    let out = git_cmd(dir, args);
    assert!(
        out.status.success(),
        "git {:?} falhou: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = git_cmd(dir, args);
    assert!(
        out.status.success(),
        "git {:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

struct Env {
    remote: TempDir,
    local: TempDir,
    /// Raiz canônica do repositório, exatamente como o aplicativo a enxerga.
    path: String,
    git: Git,
}

impl Env {
    fn dir(&self) -> &Path {
        self.local.path()
    }
}

/// Repositório local com remoto bare, branch `main` publicada e branch `feature` publicada
/// e ativa. Arquivo rastreado: `base.txt`.
fn env() -> Env {
    isolate_git_config();
    let remote = tempfile::Builder::new()
        .prefix("gitflow-fase6-remoto-")
        .tempdir()
        .unwrap();
    run_git(remote.path(), &["init", "-q", "--bare", "-b", "main"]);

    let local = tempfile::Builder::new()
        .prefix("gitflow-fase6-")
        .tempdir()
        .unwrap();
    run_git(local.path(), &["init", "-q", "-b", "main"]);
    run_git(local.path(), &["config", "user.name", "Teste"]);
    run_git(local.path(), &["config", "user.email", "teste@example.com"]);
    run_git(local.path(), &["config", "commit.gpgsign", "false"]);
    fs::write(local.path().join("base.txt"), "base\n").unwrap();
    run_git(local.path(), &["add", "-A"]);
    run_git(local.path(), &["commit", "-q", "-m", "base"]);
    run_git(
        local.path(),
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    run_git(local.path(), &["push", "-q", "-u", "origin", "main"]);
    run_git(local.path(), &["checkout", "-q", "-b", "feature"]);
    run_git(local.path(), &["push", "-q", "-u", "origin", "feature"]);

    let git = Git::locate().expect("Git não localizado");
    let path = open_repository(&git, local.path().to_str().unwrap())
        .unwrap()
        .path;
    Env {
        remote,
        local,
        path,
        git,
    }
}

fn target(branch: &str, remote_branch: &str) -> SyncTarget {
    SyncTarget {
        branch: branch.into(),
        remote: "origin".into(),
        remote_branch: remote_branch.into(),
    }
}

/// Executa `job(i)` em `n` threads liberadas ao mesmo tempo.
fn race<T, F>(n: usize, job: F) -> Vec<T>
where
    T: Send + 'static,
    F: Fn(usize) -> T + Send + Sync + 'static,
{
    let job = Arc::new(job);
    let barrier = Arc::new(Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|i| {
            let job = Arc::clone(&job);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                job(i)
            })
        })
        .collect();
    handles
        .into_iter()
        .map(|h| h.join().expect("uma thread de operação entrou em pânico"))
        .collect()
}

fn error_code<T>(result: gitflow_git::Result<T>) -> Option<ErrorCode> {
    result.err().map(|e| e.code)
}

/// Estado observável do repositório e do remoto, para provar que "nada mudou".
fn snapshot(env: &Env) -> Vec<String> {
    vec![
        git_out(env.dir(), &["rev-parse", "HEAD"]),
        git_out(env.dir(), &["branch", "--show-current"]),
        git_out(
            env.dir(),
            &["for-each-ref", "--format=%(refname) %(objectname)"],
        ),
        git_out(env.dir(), &["status", "--porcelain"]),
        git_out(
            env.remote.path(),
            &["for-each-ref", "--format=%(refname) %(objectname)"],
        ),
    ]
}

/// Integridade após disputas: objetos consistentes, sem trava do Git esquecida, sem conflito
/// pendente e sem a trava do aplicativo presa.
fn assert_intact(env: &Env) {
    assert!(
        !env.dir().join(".git").join("index.lock").exists(),
        "o Git deixou um index.lock para trás"
    );
    let fsck = git_cmd(env.dir(), &["fsck", "--no-dangling"]);
    assert!(
        fsck.status.success(),
        "git fsck falhou: {}",
        String::from_utf8_lossy(&fsck.stderr)
    );
    let status = git_out(env.dir(), &["status", "--porcelain"]);
    assert!(
        !status
            .lines()
            .any(|l| l.starts_with("UU") || l.starts_with("AA") || l.starts_with("DD")),
        "conflito inesperado:\n{status}"
    );
    assert!(
        RepoGuard::acquire(Path::new(&env.path)).is_ok(),
        "a trava do repositório não foi liberada"
    );
}

// ----------------------------------------------------------------------------
// 1. Toda operação de escrita respeita a trava
// ----------------------------------------------------------------------------

#[test]
fn every_write_operation_is_refused_while_the_repository_is_busy_and_changes_nothing() {
    let env = env();
    let before = snapshot(&env);

    let results: Vec<(&str, Option<ErrorCode>)> = {
        let _held = RepoGuard::acquire(Path::new(&env.path)).expect("trava livre no início");
        let g = &env.git;
        let p = env.path.clone();
        vec![
            (
                "create_branch",
                error_code(create_branch(
                    g,
                    &CreateBranchRequest {
                        repo_path: p.clone(),
                        name: "nova".into(),
                        base: "main".into(),
                    },
                )),
            ),
            (
                "switch_branch",
                error_code(switch_branch(
                    g,
                    &SwitchBranchRequest {
                        repo_path: p.clone(),
                        name: "main".into(),
                    },
                )),
            ),
            (
                "create_commit",
                error_code(create_commit(
                    g,
                    &CommitRequest {
                        repo_path: p.clone(),
                        files: vec!["base.txt".into()],
                        message: "x".into(),
                        expected_branch: "feature".into(),
                        fingerprint: "x".into(),
                    },
                )),
            ),
            (
                "fetch_remote",
                error_code(fetch_remote(
                    g,
                    &FetchRequest {
                        repo_path: p.clone(),
                        remote: "origin".into(),
                    },
                )),
            ),
            (
                "pull_branch",
                error_code(pull_branch(
                    g,
                    &PullRequest {
                        repo_path: p.clone(),
                        target: target("feature", "feature"),
                    },
                )),
            ),
            (
                "push_branch",
                error_code(push_branch(
                    g,
                    &PushRequest {
                        repo_path: p.clone(),
                        target: target("feature", "feature"),
                        confirm_protected_branch: false,
                        expected_head_oid: None,
                    },
                )),
            ),
            (
                "merge_branches",
                error_code(merge_branches(
                    g,
                    &MergeRequest {
                        repo_path: p.clone(),
                        source: "main".into(),
                        target: "feature".into(),
                        token: "x".into(),
                        confirmed: true,
                        confirm_target: None,
                    },
                )),
            ),
            (
                "apply_import",
                error_code(apply_import(
                    g,
                    &ApplyImportRequest {
                        repo_path: p.clone(),
                        zip_path: "inexistente.zip".into(),
                        source_prefix: String::new(),
                        base_branch: "main".into(),
                        work_branch: "importacao/x".into(),
                        plan_id: "x".into(),
                        excluded_paths: vec![],
                        confirm_overwrites: false,
                    },
                )),
            ),
            (
                "rollback_import",
                error_code(rollback_import(
                    g,
                    &ImportOperationRequest {
                        repo_path: p.clone(),
                        op_id: "x".into(),
                    },
                )),
            ),
            (
                "finish_import",
                error_code(finish_import(
                    g,
                    &ImportOperationRequest {
                        repo_path: p.clone(),
                        op_id: "x".into(),
                    },
                )),
            ),
        ]
    };

    for (name, code) in &results {
        assert_eq!(
            *code,
            Some(ErrorCode::RepositoryBusy),
            "{name}: deveria ser recusada com RepositoryBusy enquanto outra operação roda"
        );
    }
    assert_eq!(
        snapshot(&env),
        before,
        "uma operação recusada alterou o repositório"
    );

    // A trava foi liberada ao sair do escopo: a próxima operação funciona.
    create_branch(
        &env.git,
        &CreateBranchRequest {
            repo_path: env.path.clone(),
            name: "depois".into(),
            base: "main".into(),
        },
    )
    .expect("com a trava livre a operação deve funcionar");
    assert_intact(&env);
}

#[test]
fn a_busy_repository_does_not_block_another_repository() {
    let a = env();
    let b = env();
    let _held = RepoGuard::acquire(Path::new(&a.path)).unwrap();
    create_branch(
        &b.git,
        &CreateBranchRequest {
            repo_path: b.path.clone(),
            name: "livre".into(),
            base: "main".into(),
        },
    )
    .expect("outro repositório não pode ser bloqueado");
}

// ----------------------------------------------------------------------------
// 2. Disputa real entre threads
// ----------------------------------------------------------------------------

#[test]
fn racing_commits_with_the_same_review_create_exactly_one_commit() {
    let env = env();
    let git = env.git.clone();
    const THREADS: usize = 8;

    for round in 0..4 {
        let content = format!("rodada {round}\n");
        fs::write(env.dir().join("base.txt"), &content).unwrap();
        let review = prepare_commit_review(
            &git,
            &ReviewRequest {
                repo_path: env.path.clone(),
                files: vec!["base.txt".into()],
            },
        )
        .unwrap();
        let request = CommitRequest {
            repo_path: env.path.clone(),
            files: vec!["base.txt".into()],
            message: format!("disputa {round}"),
            expected_branch: review.branch.clone(),
            fingerprint: review.fingerprint.clone(),
        };
        let commits_before: usize = git_out(env.dir(), &["rev-list", "--count", "HEAD"])
            .parse()
            .unwrap();

        let results = {
            let git = git.clone();
            race(THREADS, move |_| create_commit(&git, &request))
        };

        let successes = results.iter().filter(|r| r.is_ok()).count();
        let codes: Vec<ErrorCode> = results
            .iter()
            .filter_map(|r| r.as_ref().err().map(|e| e.code))
            .collect();
        assert_eq!(
            successes, 1,
            "rodada {round}: esperava exatamente 1 commit; erros: {codes:?}"
        );
        for code in &codes {
            assert!(
                matches!(
                    code,
                    ErrorCode::RepositoryBusy
                        | ErrorCode::StaleReview
                        | ErrorCode::OperationBlocked
                        | ErrorCode::InvalidArgument
                ),
                "rodada {round}: erro inesperado em uma operação perdedora: {code:?}"
            );
        }

        let commits_after: usize = git_out(env.dir(), &["rev-list", "--count", "HEAD"])
            .parse()
            .unwrap();
        assert_eq!(
            commits_after,
            commits_before + 1,
            "rodada {round}: commits duplicados ou perdidos"
        );
        assert_eq!(
            git_out(env.dir(), &["show", "HEAD:base.txt"]),
            content.trim()
        );
        assert_eq!(
            git_out(env.dir(), &["status", "--porcelain"]),
            "",
            "rodada {round}: sobrou estado intermediário (por exemplo, intent-to-add)"
        );
        assert_intact(&env);
    }
}

#[test]
fn racing_creation_of_the_same_branch_succeeds_once() {
    let env = env();
    let main_oid = git_out(env.dir(), &["rev-parse", "main"]);
    let results = {
        let git = env.git.clone();
        let path = env.path.clone();
        race(8, move |_| {
            create_branch(
                &git,
                &CreateBranchRequest {
                    repo_path: path.clone(),
                    name: "concorrente".into(),
                    base: "main".into(),
                },
            )
        })
    };
    let codes: Vec<ErrorCode> = results
        .iter()
        .filter_map(|r| r.as_ref().err().map(|e| e.code))
        .collect();
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "erros: {codes:?}"
    );
    for code in &codes {
        assert!(
            matches!(
                code,
                ErrorCode::RepositoryBusy
                    | ErrorCode::InvalidArgument
                    | ErrorCode::OperationBlocked
            ),
            "erro inesperado: {code:?}"
        );
    }
    assert_eq!(
        git_out(env.dir(), &["branch", "--list", "concorrente"])
            .lines()
            .count(),
        1
    );
    assert_eq!(git_out(env.dir(), &["rev-parse", "concorrente"]), main_oid);
    assert_intact(&env);
}

#[test]
fn racing_creation_of_distinct_branches_never_reports_a_success_that_did_not_happen() {
    let env = env();
    let results = {
        let git = env.git.clone();
        let path = env.path.clone();
        race(8, move |i| {
            create_branch(
                &git,
                &CreateBranchRequest {
                    repo_path: path.clone(),
                    name: format!("ramo-{i}"),
                    base: "main".into(),
                },
            )
            .map(|b| b.name)
        })
    };
    let created: Vec<String> = results
        .iter()
        .filter_map(|r| r.as_ref().ok().cloned())
        .collect();
    for r in results.iter().filter_map(|r| r.as_ref().err()) {
        assert_eq!(
            r.code,
            ErrorCode::RepositoryBusy,
            "só a trava pode recusar nomes distintos"
        );
    }
    assert!(
        !created.is_empty(),
        "ao menos uma criação precisa vencer a disputa"
    );
    let existing = git_out(
        env.dir(),
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/ramo-*",
        ],
    );
    let mut existing: Vec<String> = existing.lines().map(str::to_string).collect();
    let mut created_sorted = created.clone();
    existing.sort();
    created_sorted.sort();
    assert_eq!(
        existing, created_sorted,
        "as branches existentes devem ser exatamente as reportadas"
    );
    assert_intact(&env);
}

#[test]
fn racing_mixed_operations_leave_the_repository_consistent() {
    let env = env();
    // Um arquivo alterado e revisado: o commit disputa com as demais operações.
    fs::write(env.dir().join("base.txt"), "alterado\n").unwrap();
    let review = prepare_commit_review(
        &env.git,
        &ReviewRequest {
            repo_path: env.path.clone(),
            files: vec!["base.txt".into()],
        },
    )
    .unwrap();
    let remote_main_before = git_out(env.remote.path(), &["rev-parse", "main"]);
    let remote_feature_before = git_out(env.remote.path(), &["rev-parse", "feature"]);

    let results = {
        let git = env.git.clone();
        let path = env.path.clone();
        race(7, move |i| -> (usize, Option<ErrorCode>) {
            let code = match i {
                0 => error_code(create_commit(
                    &git,
                    &CommitRequest {
                        repo_path: path.clone(),
                        files: vec!["base.txt".into()],
                        message: "misto".into(),
                        expected_branch: review.branch.clone(),
                        fingerprint: review.fingerprint.clone(),
                    },
                )),
                1 => error_code(switch_branch(
                    &git,
                    &SwitchBranchRequest {
                        repo_path: path.clone(),
                        name: "main".into(),
                    },
                )),
                2 => error_code(create_branch(
                    &git,
                    &CreateBranchRequest {
                        repo_path: path.clone(),
                        name: "misto".into(),
                        base: "main".into(),
                    },
                )),
                3 => error_code(fetch_remote(
                    &git,
                    &FetchRequest {
                        repo_path: path.clone(),
                        remote: "origin".into(),
                    },
                )),
                4 => error_code(pull_branch(
                    &git,
                    &PullRequest {
                        repo_path: path.clone(),
                        target: target("feature", "feature"),
                    },
                )),
                5 => error_code(push_branch(
                    &git,
                    &PushRequest {
                        repo_path: path.clone(),
                        target: target("feature", "feature"),
                        confirm_protected_branch: false,
                        expected_head_oid: None,
                    },
                )),
                _ => error_code(merge_branches(
                    &git,
                    &MergeRequest {
                        repo_path: path.clone(),
                        source: "main".into(),
                        target: "feature".into(),
                        token: "obsoleto".into(),
                        confirmed: true,
                        confirm_target: None,
                    },
                )),
            };
            (i, code)
        })
    };

    for (i, code) in &results {
        if let Some(code) = code {
            assert!(
                matches!(
                    code,
                    ErrorCode::RepositoryBusy
                        | ErrorCode::StaleReview
                        | ErrorCode::OperationBlocked
                        | ErrorCode::InvalidArgument
                ),
                "operação {i}: erro inesperado em uma disputa: {code:?}"
            );
        }
    }
    // O envio pode legitimamente ocorrer depois do commit local; o que nunca pode acontecer é
    // publicar algo diferente do tip local de `feature` ou tocar em outra branch do remoto.
    let remote_main = git_out(env.remote.path(), &["rev-parse", "main"]);
    assert_eq!(
        remote_main, remote_main_before,
        "a branch main do remoto foi alterada"
    );
    let remote_feature = git_out(env.remote.path(), &["rev-parse", "feature"]);
    let local_feature = git_out(env.dir(), &["rev-parse", "feature"]);
    assert!(
        remote_feature == remote_feature_before || remote_feature == local_feature,
        "o remoto recebeu um commit que não é o tip local de feature"
    );
    assert_intact(&env);
}
