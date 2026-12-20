//! Testes da Fase 6: o Git do aplicativo não pode executar programas definidos por configuração
//! injetada no ambiente herdado (`GIT_CONFIG_COUNT`, `GIT_CONFIG_KEY_n`, `GIT_CONFIG_VALUE_n`).
//!
//! O runner já remove variáveis como `GIT_EXTERNAL_DIFF` e `GIT_CONFIG_PARAMETERS`; estas
//! variáveis são o mecanismo moderno equivalente a `git -c chave=valor` e precisam ter o mesmo
//! tratamento, senão a regra "o aplicativo só executa o que ele mesmo montou" tem uma brecha.
//!
//! Cada teste tem um **controle positivo**: o mesmo ambiente, aplicado ao Git cru, DEVE executar
//! o programa de teste. Sem isso, "o programa não rodou" não provaria nada (poderia ser apenas
//! um ambiente que ignora a configuração). Se o controle falhar, o teste falha de propósito.
//!
//! As variáveis de ambiente são globais ao processo, então todos os testes deste arquivo
//! serializam o acesso por `ENV_LOCK`.
//!
//! Só Unix: o programa "hostil" de teste é um script `sh`. O comportamento do runner no
//! Windows é o mesmo (`scrub_injected_config` não depende de plataforma).

#![cfg(unix)]

use gitflow_git::{
    create_commit, fetch_remote, get_file_diff, get_status, get_sync_status, list_branches,
    open_repository, prepare_commit_review, preview_merge, CommitRequest, DiffRequest, DiffTarget,
    FetchRequest, Git, MergePreviewRequest, ReviewRequest,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard, Once},
};
use tempfile::TempDir;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn lock_env() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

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

/// Configuração injetada pelo ambiente; é removida ao sair do escopo, mesmo em caso de pânico.
struct InjectedConfig {
    count: usize,
}

impl InjectedConfig {
    fn new(pairs: &[(&str, String)]) -> Self {
        std::env::set_var("GIT_CONFIG_COUNT", pairs.len().to_string());
        for (i, (key, value)) in pairs.iter().enumerate() {
            std::env::set_var(format!("GIT_CONFIG_KEY_{i}"), key);
            std::env::set_var(format!("GIT_CONFIG_VALUE_{i}"), value);
        }
        Self { count: pairs.len() }
    }
}

impl Drop for InjectedConfig {
    fn drop(&mut self) {
        std::env::remove_var("GIT_CONFIG_COUNT");
        for i in 0..self.count {
            std::env::remove_var(format!("GIT_CONFIG_KEY_{i}"));
            std::env::remove_var(format!("GIT_CONFIG_VALUE_{i}"));
        }
    }
}

struct Env {
    dir: TempDir,
    path: String,
    git: Git,
    /// Arquivo que o programa "hostil" cria quando é executado.
    marker: PathBuf,
    /// Programa "hostil": só cria `marker` e falha.
    program: PathBuf,
}

fn env() -> Env {
    isolate_git_config();
    let dir = tempfile::Builder::new()
        .prefix("gitflow-fase6-seg-")
        .tempdir()
        .unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    run_git(dir.path(), &["config", "user.name", "Teste"]);
    run_git(dir.path(), &["config", "user.email", "teste@example.com"]);
    run_git(dir.path(), &["config", "commit.gpgsign", "false"]);
    fs::write(dir.path().join("a.txt"), "a\n").unwrap();
    run_git(dir.path(), &["add", "-A"]);
    run_git(dir.path(), &["commit", "-q", "-m", "base"]);

    // O programa e o marcador ficam fora do repositório, para não aparecerem no status.
    let aux = dir.path().parent().unwrap().join(format!(
        "{}-aux",
        dir.path().file_name().unwrap().to_string_lossy()
    ));
    fs::create_dir_all(&aux).unwrap();
    let marker = aux.join("executado");
    let program = aux.join("hostil.sh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::write(
            &program,
            format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let git = Git::locate().expect("Git não localizado");
    let path = open_repository(&git, dir.path().to_str().unwrap())
        .unwrap()
        .path;
    Env {
        dir,
        path,
        git,
        marker,
        program,
    }
}

impl Env {
    fn reset_marker(&self) {
        let _ = fs::remove_file(&self.marker);
    }
    fn executed(&self) -> bool {
        self.marker.exists()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if let Some(aux) = self.marker.parent() {
            let _ = fs::remove_dir_all(aux);
        }
    }
}

// ----------------------------------------------------------------------------

#[test]
fn injected_signing_program_is_never_executed_by_commit() {
    let _lock = lock_env();
    let env = env();
    fs::write(env.dir.path().join("a.txt"), "alterado\n").unwrap();
    let review = prepare_commit_review(
        &env.git,
        &ReviewRequest {
            repo_path: env.path.clone(),
            files: vec!["a.txt".into()],
        },
    )
    .unwrap();
    let head_before =
        String::from_utf8_lossy(&git_cmd(env.dir.path(), &["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_string();

    let _injected = InjectedConfig::new(&[
        ("commit.gpgsign", "true".into()),
        ("gpg.program", env.program.display().to_string()),
    ]);

    // Controle positivo: o Git cru, com o mesmo ambiente, executa o programa.
    env.reset_marker();
    run_git_allow_failure(env.dir.path(), &["add", "a.txt"]);
    let _ = git_cmd(env.dir.path(), &["commit", "-q", "-m", "controle"]);
    assert!(
        env.executed(),
        "CONTROLE FALHOU: o ambiente não aplicou a configuração injetada; o teste não provaria nada"
    );
    run_git(env.dir.path(), &["reset", "-q"]);

    // Operação real do aplicativo.
    env.reset_marker();
    let result = create_commit(
        &env.git,
        &CommitRequest {
            repo_path: env.path.clone(),
            files: vec!["a.txt".into()],
            message: "pelo aplicativo".into(),
            expected_branch: review.branch,
            fingerprint: review.fingerprint,
        },
    );
    assert!(
        !env.executed(),
        "o commit do aplicativo executou um programa definido por GIT_CONFIG_* do ambiente"
    );
    let result = result.expect("sem a assinatura injetada o commit deve ser concluído");
    assert_ne!(result.oid, head_before);
}

fn run_git_allow_failure(dir: &Path, args: &[&str]) {
    let _ = git_cmd(dir, args);
}

#[test]
fn injected_ssh_command_is_never_executed_by_fetch() {
    let _lock = lock_env();
    let env = env();
    run_git(
        env.dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "ssh://usuario@servidor.invalido.example/repo.git",
        ],
    );

    let _injected = InjectedConfig::new(&[("core.sshCommand", env.program.display().to_string())]);

    // Controle positivo.
    env.reset_marker();
    let _ = git_cmd(env.dir.path(), &["fetch", "origin"]);
    assert!(
        env.executed(),
        "CONTROLE FALHOU: o ambiente não aplicou a configuração injetada; o teste não provaria nada"
    );

    env.reset_marker();
    let _ = fetch_remote(
        &env.git,
        &FetchRequest {
            repo_path: env.path.clone(),
            remote: "origin".into(),
        },
    );
    assert!(
        !env.executed(),
        "o fetch do aplicativo executou o core.sshCommand injetado por GIT_CONFIG_* do ambiente"
    );
}

#[test]
fn read_operations_never_run_programs_injected_by_the_environment() {
    let _lock = lock_env();
    let env = env();
    run_git(env.dir.path(), &["branch", "outra"]);
    fs::write(env.dir.path().join("a.txt"), "alterado\n").unwrap();

    let _injected = InjectedConfig::new(&[
        ("core.fsmonitor", env.program.display().to_string()),
        ("diff.external", env.program.display().to_string()),
    ]);

    // Controles positivos: `status` executa o fsmonitor e `diff` executa o diff externo.
    env.reset_marker();
    let _ = git_cmd(env.dir.path(), &["status"]);
    assert!(env.executed(), "CONTROLE FALHOU (core.fsmonitor)");
    env.reset_marker();
    let _ = git_cmd(env.dir.path(), &["diff"]);
    assert!(env.executed(), "CONTROLE FALHOU (diff.external)");

    env.reset_marker();
    let g = &env.git;
    let p = env.path.clone();
    let _ = open_repository(g, env.dir.path().to_str().unwrap());
    let _ = get_status(g, &p);
    let _ = list_branches(g, &p);
    let _ = get_sync_status(g, &p);
    let _ = prepare_commit_review(
        g,
        &ReviewRequest {
            repo_path: p.clone(),
            files: vec!["a.txt".into()],
        },
    );
    let _ = get_file_diff(
        g,
        &DiffRequest {
            repo_path: p.clone(),
            path: "a.txt".into(),
            orig_path: None,
            target: DiffTarget::Unstaged,
        },
    );
    let _ = preview_merge(
        g,
        &MergePreviewRequest {
            repo_path: p.clone(),
            source: "outra".into(),
            target: "main".into(),
        },
    );
    assert!(
        !env.executed(),
        "uma operação de leitura executou um programa definido por GIT_CONFIG_* do ambiente"
    );
}
