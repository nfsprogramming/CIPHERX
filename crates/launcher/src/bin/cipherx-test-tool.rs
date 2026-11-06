//! `cipherx-test-tool` — controlled process-management test fixture (Phase 6 §56).
//!
//! A harmless executable used by the launcher test suite in place of real
//! security tools. It supports the behaviors needed to exercise process
//! lifecycle handling:
//!
//! ```text
//! --success                        exit 0
//! --fail                           exit 1
//! --exit-code <N>                  exit N
//! --sleep <MS>                     sleep MS milliseconds before continuing
//! --stdout <TEXT>                  write TEXT to stdout
//! --stderr <TEXT>                  write TEXT to stderr
//! --print-args                     print every remaining argument, one per line
//! --print-env <KEY>                print the value of environment variable KEY
//! --print-cwd                      print the current working directory
//! --path                           print this executable's own path
//! --exit-if-arg-equals <N> <C>     exit C when any later argument equals N exactly
//! --exit-if-env <KEY> <VALUE>      exit 0 when KEY equals VALUE, else 1
//! ```
//!
//! Arguments are processed left to right so a single invocation can combine
//! behaviors (e.g. `--stdout hi --sleep 100 --exit-code 42`).

use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    let mut requested_exit: Option<u8> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--success" => requested_exit = Some(0),
            "--fail" => requested_exit = Some(1),
            "--exit-code" => {
                requested_exit = args.next().and_then(|value| value.parse::<u8>().ok());
                if requested_exit.is_none() {
                    eprintln!("cipherx-test-tool: --exit-code requires a number");
                    return ExitCode::from(2);
                }
            }
            "--sleep" => {
                let millis = match args.next().and_then(|value| value.parse::<u64>().ok()) {
                    Some(millis) => millis,
                    None => {
                        eprintln!("cipherx-test-tool: --sleep requires milliseconds");
                        return ExitCode::from(2);
                    }
                };
                std::thread::sleep(Duration::from_millis(millis));
            }
            "--stdout" => match args.next() {
                Some(text) => println!("{text}"),
                None => {
                    eprintln!("cipherx-test-tool: --stdout requires text");
                    return ExitCode::from(2);
                }
            },
            "--stderr" => match args.next() {
                Some(text) => eprintln!("{text}"),
                None => {
                    eprintln!("cipherx-test-tool: --stderr requires text");
                    return ExitCode::from(2);
                }
            },
            "--print-args" => {
                for remaining in args.by_ref() {
                    println!("{remaining}");
                }
            }
            "--print-env" => match args.next() {
                Some(key) => {
                    let value = std::env::var(&key).unwrap_or_else(|_| "(unset)".to_string());
                    println!("{key}={value}");
                }
                None => {
                    eprintln!("cipherx-test-tool: --print-env requires a variable name");
                    return ExitCode::from(2);
                }
            },
            "--exit-if-arg-equals" => {
                // Consumes <needle> <code>; exits with <code> when any later
                // argument equals <needle> exactly (literal-passing probe).
                let (needle, code) = match (args.next(), args.next()) {
                    (Some(needle), Some(code)) => (needle, code),
                    _ => {
                        eprintln!(
                            "cipherx-test-tool: --exit-if-arg-equals requires <needle> <code>"
                        );
                        return ExitCode::from(2);
                    }
                };
                let code: u8 = match code.parse() {
                    Ok(code) => code,
                    Err(_) => {
                        eprintln!("cipherx-test-tool: --exit-if-arg-equals code must be a number");
                        return ExitCode::from(2);
                    }
                };
                let matched = args.by_ref().any(|remaining| remaining == needle);
                return ExitCode::from(if matched { code } else { 1 });
            }
            "--exit-if-env" => {
                // Consumes <key> <value>; exits 0 when the variable matches.
                let (key, expected) = match (args.next(), args.next()) {
                    (Some(key), Some(expected)) => (key, expected),
                    _ => {
                        eprintln!("cipherx-test-tool: --exit-if-env requires <key> <value>");
                        return ExitCode::from(2);
                    }
                };
                let actual = std::env::var(&key).unwrap_or_default();
                return ExitCode::from(if actual == expected { 0 } else { 1 });
            }
            "--path" => match std::env::current_exe() {
                Ok(path) => println!("{}", path.display()),
                Err(error) => {
                    eprintln!("cipherx-test-tool: cannot resolve own path: {error}");
                    return ExitCode::from(2);
                }
            },
            other => {
                eprintln!("cipherx-test-tool: unknown argument '{other}'");
                return ExitCode::from(2);
            }
        }
    }

    ExitCode::from(requested_exit.unwrap_or(0))
}
