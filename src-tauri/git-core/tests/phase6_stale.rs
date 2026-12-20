//! Testes da Fase 6: o commit precisa ser recusado, sem efeito algum, quando o repositório muda
//! entre a revisão apresentada ao usuário e a confirmação.
//!
//! A Fase 2 já cobre "o conteúdo do arquivo mudou". Aqui entram as outras formas de o estado
//! mudar por fora do aplicativo (terminal, outro programa): o HEAD avança, a branch ativa é
//! trocada, o arquivo revisado é apagado ou a alteração revisada é desfeita.

use gitflow_git::{
    create_commit, open_repository, prepare_commit_review, CommitRequest, ErrorCode, Git,
    ReviewRequest,
};
use std::{fs, path::Path, process::Command, sync::Once};
use tempfile::TempDir;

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
    dir: TempDir,
    path: String,
    git: Git,
}

fn env() -> Env {
    isolate_git_config();
    let dir = tempfile::Builder::new()
        .prefix("gitflow-fase6-stale-")
        .tempdir()
        .unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    run_git(dir.path(), &["config", "user.name", "Teste"]);
    run_git(dir.path(), &["config", "user.email", "teste@example.com"]);
    run_git(dir.path(), &["config", "commit.gpgsign", "false"]);
    fs::write(dir.path().join("a.txt"), "a\n").unwrap();
    fs::write(dir.path().join("z.txt"), "z\n").unwrap();
    run_git(dir.path(), &["add", "-A"]);
    run_git(dir.path(), &["commit", "-q", "-m", "base"]);
    let git = Git::locate().expect("Git não localizado");
    let path = open_repository(&git, dir.path().to_str().unwrap())
        .unwrap()
        .path;
    Env { dir, path, git }
}

/// Altera `a.txt` e devolve o pedido de commit baseado na revisão atual.
fn reviewed_commit(env: &Env) -> CommitRequest {
    fs::write(env.dir.path().join("a.txt"), "revisado\n").unwrap();
    let review = prepare_commit_review(
        &env.git,
        &ReviewRequest {
            repo_path: env.path.clone(),
            files: vec!["a.txt".into()],
        },
    )
    .unwrap();
    CommitRequest {
        repo_path: env.path.clone(),
        files: vec!["a.txt".into()],
        message: "não deve ser criado".into(),
        expected_branch: review.branch,
        fingerprint: review.fingerprint,
    }
}

fn head(env: &Env) -> String {
    git_out(env.dir.path(), &["rev-parse", "HEAD"])
}

#[test]
fn commit_is_refused_when_head_moved_after_the_review() {
    let env = env();
    let request = reviewed_commit(&env);

    // Alguém registra outro arquivo por fora, no mesmo branch, depois da revisão.
    fs::write(env.dir.path().join("z.txt"), "z externo\n").unwrap();
    run_git(env.dir.path(), &["add", "z.txt"]);
    run_git(env.dir.path(), &["commit", "-q", "-m", "externo"]);
    let external_head = head(&env);

    let err = create_commit(&env.git, &request).unwrap_err();
    assert_eq!(err.code, ErrorCode::StaleReview);
    assert_eq!(
        head(&env),
        external_head,
        "nenhum commit novo pode ter sido criado"
    );
    assert_eq!(
        fs::read_to_string(env.dir.path().join("a.txt")).unwrap(),
        "revisado\n",
        "o trabalho do usuário precisa ser preservado"
    );
    assert_eq!(
        git_out(env.dir.path(), &["status", "--porcelain"]),
        "M a.txt"
    );
}

#[test]
fn commit_is_refused_when_the_active_branch_changed_after_the_review() {
    let env = env();
    let request = reviewed_commit(&env);
    let main_head = head(&env);

    // A troca mantém a alteração não commitada (mesmo HEAD, outra branch).
    run_git(env.dir.path(), &["checkout", "-q", "-b", "outra"]);

    let err = create_commit(&env.git, &request).unwrap_err();
    assert_eq!(err.code, ErrorCode::StaleReview);
    assert_eq!(head(&env), main_head);
    assert_eq!(
        git_out(env.dir.path(), &["rev-parse", "main"]),
        main_head,
        "main não pode andar"
    );
    assert_eq!(
        git_out(env.dir.path(), &["status", "--porcelain"]),
        "M a.txt"
    );
}

#[test]
fn commit_is_refused_when_the_reviewed_file_was_deleted_after_the_review() {
    let env = env();
    let request = reviewed_commit(&env);
    let before = head(&env);

    fs::remove_file(env.dir.path().join("a.txt")).unwrap();

    let err = create_commit(&env.git, &request).unwrap_err();
    assert_eq!(err.code, ErrorCode::StaleReview);
    assert_eq!(head(&env), before);
    assert!(
        !env.dir.path().join("a.txt").exists(),
        "o arquivo não pode ser recriado pelo commit"
    );
    assert_eq!(
        git_out(env.dir.path(), &["status", "--porcelain"]),
        "D a.txt"
    );
}

#[test]
fn commit_is_refused_when_the_reviewed_change_was_undone_after_the_review() {
    let env = env();
    let request = reviewed_commit(&env);
    let before = head(&env);

    // A alteração revisada deixa de existir: não há mais o que registrar.
    run_git(env.dir.path(), &["checkout", "--", "a.txt"]);

    let err = create_commit(&env.git, &request).unwrap_err();
    assert!(
        matches!(
            err.code,
            ErrorCode::StaleReview | ErrorCode::OperationBlocked | ErrorCode::InvalidArgument
        ),
        "código inesperado: {:?}",
        err.code
    );
    assert_eq!(
        head(&env),
        before,
        "não pode surgir commit vazio nem diferente do revisado"
    );
    assert_eq!(git_out(env.dir.path(), &["status", "--porcelain"]), "");
}
