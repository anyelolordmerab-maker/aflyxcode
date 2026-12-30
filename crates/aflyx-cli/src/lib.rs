//! `aflyx` — the command line interface (port of `packages/cli`).

mod acp;
mod askpass;
mod clack;
mod cli;
mod client;
mod commands;
mod connection;
mod port_owner;
mod release;
mod remote_tunnel;
mod run;
mod runtime;
mod serve;
mod service;
mod shutdown;
mod signals;
mod term;
mod ui;
mod web_ui;

use cli::Outcome;

/// The aflyx build, e.g. `1.2.0+abc1234` (release tag and commit): `AFLYX_BUILD_VERSION`, set by the release
/// workflow or worked out from `git describe` by build.rs. Only `--version` and the log show it; everything
/// aflyx-compatible (user agent, plugins, service registration) keeps `aflyx_util::version::VERSION`.
pub const BUILD: Option<&str> = match option_env!("AFLYX_BUILD_VERSION") {
    Some(v) if !v.is_empty() => Some(v),
    _ => None,
};

pub fn main_with_argv(argv: Vec<String>) {
    // Keep requests to the local service off any proxy (`index.ts`): both spellings get the merged list, which every
    // child process inherits.
    // SAFETY: nothing else runs yet; this is the first thing the process does.
    unsafe { aflyx_util::proxy::merge_process_no_proxy() };
    // The pane's OSC 7577 program resume token must not reach any child: the service, shells or session environments
    // (2.4.6, #68676).
    // SAFETY: as above, still single-threaded.
    unsafe { std::env::remove_var("OSC7577_TOKEN") };
    // SSH askpass helper mode never parses CLI args (`index.ts:23-26`).
    if std::env::var_os("AFLYX_SSH_ASKPASS_PORT").is_some_and(|v| !v.is_empty()) {
        std::process::exit(askpass::run());
    }
    let _ = connection::startup_dir();
    let root = cli::spec::root();
    let outcome = cli::resolve(&root, &argv);

    // Internal: print the decoded handler input like the TS framework would (`tests/parse.rs`).
    if let Outcome::Run(inv) = &outcome
        && std::env::var("AFLYX_CLI_PARSE_DUMP").as_deref() == Ok("1")
    {
        println!(
            "HANDLER {} {} {}",
            inv.leaf(),
            inv.input.dump(),
            inv.settings.dump()
        );
        return;
    }
    if let Outcome::Run(inv) = &outcome {
        cli::set_settings(inv.settings.clone());
    }

    // `Global` (with `$AFLYX_CONFIG_DIR` as config) is acquired for every command: it creates
    // the standard directories.
    let global = match aflyx_util::Global::acquire() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    };

    // Executables a Windows upgrade moved aside (no-op elsewhere).
    release::cleanup_old();
    let outcome = match outcome {
        Outcome::Wizard { path } => match cli::run_wizard(&root, &argv, &path) {
            Ok(outcome) => {
                if let Outcome::Run(inv) = &outcome {
                    cli::set_settings(inv.settings.clone());
                }
                outcome
            }
            Err(code) => std::process::exit(code),
        },
        other => other,
    };
    // Every invocation is logged, a parse failure or `--help` too (upstream logs before parsing); `service set`
    // values stay out of the log.
    let logged = serde_json::to_string(&cli::logged_args(&argv)).unwrap_or_default();
    let (log_level, print_logs, role) = match &outcome {
        Outcome::Run(inv) => (
            inv.log_level.as_deref(),
            inv.print_logs,
            if inv.name == "serve" { "server" } else { "cli" },
        ),
        _ => (None, false, "cli"),
    };
    if print_logs {
        unsafe { std::env::set_var("AFLYX_PRINT_LOGS", "1") };
    }
    aflyx_util::log::init(
        &global.log_file(aflyx_util::version::CHANNEL),
        role,
        log_level,
    );
    aflyx_util::panic::install();
    tracing::info!(
        version = aflyx_util::version::VERSION,
        build = BUILD.unwrap_or(""),
        channel = aflyx_util::version::CHANNEL,
        local = aflyx_util::version::local(),
        args = %logged,
        "cli starting"
    );
    let inv = match outcome {
        Outcome::Run(inv) => inv,
        other => {
            let code = cli::emit(&root, &other);
            if other.fails() {
                tracing::error!(cause = cli::SHOW_HELP_CAUSE, args = %logged, "cli process failed");
            }
            std::process::exit(code)
        }
    };

    // The default and minimal interfaces own their richer TUI welcome animation. Other
    // interactive CLI commands get a short wordmark reveal; help/version and piped output
    // have already exited above or are excluded by TTY detection.
    if !matches!(inv.name.as_str(), "" | "mini" | "serve" | "acp" | "api") {
        term::brand_intro();
    }

    // `serve --service` loads the service's saved environment itself (723a2f689): Desktop, systemd and
    // direct launches start it without the variables a CLI-spawned service inherits. Upstream merges it
    // after the incumbent check; nothing before that check reads these variables (its probe ignores
    // proxy settings, and an incumbent ends the process), so merging it here, before the runtime's
    // threads start, is equivalent.
    if inv.name == "serve" && inv.input.flag("service") && !inv.input.flag("stdio") {
        // An invalid config fails the command itself, once it reads the config.
        let env = service::ServiceConfig::new(&global)
            .read()
            .ok()
            .and_then(|info| info.env);
        for (key, value) in env.unwrap_or_default() {
            // SAFETY: single-threaded here except the log-trim thread, which never reads the environment.
            unsafe { std::env::set_var(key, value) };
        }
    }

    // The runtime's threads poll large futures (a session's turn, a provider call), so they get the stack the main
    // thread has (8 MiB; see build.rs for Windows) instead of tokio's 2 MiB. Pages are committed only as used.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(8 << 20)
        .build()
        .expect("tokio runtime");
    // `run` and `serve` cancel their own work on a stop signal and return; any other command is interrupted.
    let graceful = matches!(inv.name.as_str(), "run" | "serve");
    let code = rt.block_on(async move {
        signals::install(!graceful);
        let dispatched = if graceful {
            commands::dispatch(&global, &inv).await
        } else {
            tokio::select! {
                r = commands::dispatch(&global, &inv) => r,
                name = signals::stopped() => Ok(signals::exit_code(name)),
            }
        };
        signals::finish_deferred().await;
        match dispatched {
            Ok(code) => code,
            // A handler that answered with help (`CliError.ShowHelp`) has printed it already.
            Err(e) if e.downcast_ref::<cli::ShowHelp>().is_some() => {
                tracing::error!(cause = cli::SHOW_HELP_CAUSE, args = %logged, "cli process failed");
                1
            }
            Err(e) => {
                tracing::error!(cause = %e, args = %logged, "cli process failed");
                if e.downcast_ref::<remote_tunnel::Inspected>().is_some() {
                    term::write_stderr(&format!("{e}\n"));
                } else {
                    term::write_stderr(&format!("Error: {e}\n"));
                }
                1
            }
        }
    });
    rt.shutdown_timeout(std::time::Duration::from_millis(100));
    // `defaultTeardown`: an interrupted process exits 130, or 143 after a SIGTERM, whatever the command reported.
    let code = signals::received().map(signals::exit_code).unwrap_or(code);
    // process.exit drops output still queued for a pipe; ending the streams waits for it.
    {
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
    }
    std::process::exit(code);
}
