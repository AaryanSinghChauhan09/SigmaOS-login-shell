#![forbid(unsafe_code)]
//! SigmaOS-login-shell CLI — chsh-style login shell tool.
//!
//!   chsh-shell list                 All users + shells
//!   chsh-shell get USER             Show user's shell
//!   chsh-shell set USER SHELL       Change login shell
//!   chsh-shell shells                Valid shells (/etc/shells)
//!   chsh-shell users-of SHELL       Users with a given shell
//!
//! Env: SIGMAOS_PASSWD, SIGMAOS_SHELLS.

use std::process::ExitCode;

use login_shell::{get_user, list_users, set_shell, users_with_shell, valid_shells};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-login-shell: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-login-shell <command>\n\
         \n\
         commands:\n\
         \x20 list\n\
         \x20 get USER\n\
         \x20 set USER SHELL\n\
         \x20 shells\n\
         \x20 users-of SHELL";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        help();
    }
    match args[0].as_str() {
        "list" => match list_users() {
            Ok(users) => {
                for u in users {
                    println!("{}\t{}\t{}", u.name, u.uid, u.shell);
                }
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "get" => {
            let Some(name) = args.get(1) else { usage() };
            match get_user(name) {
                Ok(u) => {
                    println!("{}", u.shell);
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "set" => {
            if args.len() < 3 {
                usage();
            }
            match set_shell(&args[1], &args[2]) {
                Ok(()) => {
                    println!("{} shell → {}", args[1], args[2]);
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "shells" => {
            for s in valid_shells() {
                println!("{s}");
            }
            ExitCode::SUCCESS
        }
        "users-of" => {
            let Some(shell) = args.get(1) else { usage() };
            match users_with_shell(shell) {
                Ok(users) => {
                    for u in users {
                        println!("{}", u.name);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        _ => usage(),
    }
}
