mod cli;
mod gui;
mod look;
mod motion;
mod scene;
mod sound;
mod tray;
mod treemap;

use clap::Parser;

fn main() -> std::process::ExitCode {
    let args = cli::Args::parse();
    let Some(env) = sapu_core::Env::detect() else {
        eprintln!("HOME tidak diketahui");
        return 2.into();
    };
    let result = match args.command {
        None => gui::run(env).map_err(|e| e.to_string()),
        Some(c) => cli::run(env, c),
    };
    match result {
        Ok(()) => 0.into(),
        Err(e) => {
            eprintln!("Gagal: {e}");
            1.into()
        }
    }
}
