//! Testes da Fase 6: o envio (`push`) só leva o que foi revisado.
//!
//! O usuário revisa "N commits serão enviados" com o commit mais recente da branch (`headOid`).
//! Se a branch mudar depois (outro commit, `--amend`, `reset`), o envio é recusado com
//! `StaleReview` e nada chega ao remoto. Git real e remoto bare local.

use gitflow_git::{
    get_sync_status, open_repository, push_branch, ErrorCode, Git, PushRequest, SyncTarget,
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
    remote: TempDir,
    local: TempDir,
    path: String,
    git: Git,
}

/// Local em `feature`, publicada, com UM commit local ainda não enviado.
fn env_with_one_unpushed_commit() -> Env {
    isolate_git_config();
    let remote = tempfile::Builder::new()
        .prefix("gitflow-fase6-push-remoto-")
        .tempdir()
        .unwrap();
    run_git(remote.path(), &["init", "-q", "--bare", "-b", "main"]);
    let local = tempfile::Builder::new()
        .prefix("gitflow-fase6-push-")
        .tempdir()
        .unwrap();
    let d = local.path();
    run_git(d, &["init", "-q", "-b", "main"]);
    run_git(d, &["config", "user.name", "Teste"]);
    run_git(d, &["config", "user.email", "teste@example.com"]);
    run_git(d, &["config", "commit.gpgsign", "false"]);
    fs::write(d.join("a.txt"), "base\n").unwrap();
    run_git(d, &["add", "-A"]);
    run_git(d, &["commit", "-q", "-m", "base"]);
    run_git(
        d,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    run_git(d, &["push", "-q", "-u", "origin", "main"]);
    run_git(d, &["checkout", "-q", "-b", "feature"]);
    run_git(d, &["push", "-q", "-u", "origin", "feature"]);
    fs::write(d.join("a.txt"), "revisado\n").unwrap();
    run_git(d, &["commit", "-q", "-am", "revisado"]);

    let git = Git::locate().expect("Git não localizado");
    let path = open_repository(&git, d.to_str().unwrap()).unwrap().path;
    Env {
        remote,
        local,
        path,
        git,
    }
}

impl Env {
    fn dir(&self) -> &Path {
        self.local.path()
    }
    fn remote_feature(&self) -> String {
        git_out(self.remote.path(), &["rev-parse", "feature"])
    }
    fn reviewed_head(&self) -> String {
        get_sync_status(&self.git, &self.path)
            .unwrap()
            .head_oid
            .expect("head local")
    }
    fn request(&self, expected: Option<String>) -> PushRequest {
        PushRequest {
            repo_path: self.path.clone(),
            target: SyncTarget {
                branch: "feature".into(),
                remote: "origin".into(),
                remote_branch: "feature".into(),
            },
            confirm_protected_branch: false,
            expected_head_oid: expected,
        }
    }
}

#[test]
fn push_with_the_reviewed_head_sends_exactly_that_commit() {
    let env = env_with_one_unpushed_commit();
    let reviewed = env.reviewed_head();

    let result = push_branch(&env.git, &env.request(Some(reviewed.clone()))).unwrap();

    assert_eq!(result.local_oid, reviewed);
    assert_eq!(result.pushed_commits, 1);
    assert_eq!(env.remote_feature(), reviewed);
}

#[test]
fn push_is_refused_when_a_new_commit_appeared_after_the_review() {
    let env = env_with_one_unpushed_commit();
    let reviewed = env.reviewed_head();
    let remote_before = env.remote_feature();

    // Depois de o usuário revisar "1 commit", surge outro por fora do aplicativo.
    fs::write(env.dir().join("a.txt"), "surpresa\n").unwrap();
    run_git(env.dir(), &["commit", "-q", "-am", "surpresa"]);
    let new_head = git_out(env.dir(), &["rev-parse", "HEAD"]);
    assert_ne!(new_head, reviewed);

    let err = push_branch(&env.git, &env.request(Some(reviewed))).unwrap_err();

    assert_eq!(err.code, ErrorCode::StaleReview);
    assert_eq!(
        env.remote_feature(),
        remote_before,
        "nada pode ter sido enviado"
    );
    assert_eq!(
        git_out(env.dir(), &["rev-parse", "HEAD"]),
        new_head,
        "a branch local não muda"
    );
}

#[test]
fn push_is_refused_when_the_reviewed_commit_was_rewritten() {
    let env = env_with_one_unpushed_commit();
    let reviewed = env.reviewed_head();
    let remote_before = env.remote_feature();

    run_git(env.dir(), &["commit", "-q", "--amend", "-m", "reescrito"]);

    let err = push_branch(&env.git, &env.request(Some(reviewed))).unwrap_err();
    assert_eq!(err.code, ErrorCode::StaleReview);
    assert_eq!(env.remote_feature(), remote_before);
}

#[test]
fn push_without_an_expected_head_keeps_the_previous_behavior() {
    let env = env_with_one_unpushed_commit();
    let head = env.reviewed_head();

    push_branch(&env.git, &env.request(None)).unwrap();

    assert_eq!(env.remote_feature(), head);
}
