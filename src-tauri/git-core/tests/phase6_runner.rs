//! Testes da Fase 6: ciclo de vida dos processos disparados pelo runner.
//!
//! Quando o Git estoura o tempo limite, quem foi iniciado por ele (hook, `ssh`, credential
//! helper, filtro) não pode ficar rodando em segundo plano: um `push` "cancelado" que continua
//! enviando dados deixaria o usuário sem saber o que aconteceu de fato.
//!
//! O teste usa um "git" falso em script, que cria um processo filho de longa duração e grava
//! o PID dele. Assim a prova não depende de hooks do Git, que variam entre ambientes.

#![cfg(unix)]

use gitflow_git::{runner::RunOptions, ErrorCode, Git};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    thread,
    time::{Duration, Instant},
};

/// `true` se o processo existe e não é apenas um zumbi à espera de ser recolhido.
fn is_running(pid: u32) -> bool {
    match fs::read_to_string(format!("/proc/{pid}/stat")) {
        // O estado vem depois do nome do processo, que fica entre parênteses.
        Ok(stat) => stat
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().next().map(|s| s != "Z"))
            .unwrap_or(false),
        Err(_) if Path::new("/proc/self").exists() => false,
        Err(_) => std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .map(|s| s.success())
            .unwrap_or(false),
    }
}

fn wait_for_pid(file: &Path) -> u32 {
    for _ in 0..100 {
        if let Ok(text) = fs::read_to_string(file) {
            if let Ok(pid) = text.trim().parse() {
                return pid;
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("o git falso não registrou o PID do processo filho");
}

#[test]
fn timeout_also_terminates_processes_started_by_git() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("filho.pid");
    let fake = dir.path().join("fake-git");
    fs::write(
        &fake,
        format!(
            "#!/bin/sh\nsleep 60 </dev/null >/dev/null 2>&1 &\necho $! > '{}'\nwait\n",
            pid_file.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();

    let opts = RunOptions {
        timeout: Duration::from_millis(700),
        ..RunOptions::default()
    };
    let started = Instant::now();
    let err = Git::with_program(&fake)
        .run(None, &["status"], &opts)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Timeout);
    assert!(started.elapsed() < Duration::from_secs(5));

    let child = wait_for_pid(&pid_file);
    // Dá um instante para o sinal ser entregue antes de concluir que o processo sobreviveu.
    let mut alive = true;
    for _ in 0..40 {
        if !is_running(child) {
            alive = false;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    if alive {
        // Não deixa lixo no computador de quem roda a suíte.
        let _ = std::process::Command::new("kill")
            .args(["-9", &child.to_string()])
            .status();
    }
    assert!(
        !alive,
        "o processo filho {child} continuou rodando depois do timeout do Git"
    );
}
