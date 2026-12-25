mod about;
mod bubbles;
mod cli;
mod gui;
mod language;
mod login;
mod look;
mod motion;
mod scene;
mod sound;
mod tray;

fn main() -> std::process::ExitCode {
    let Some(env) = sapu_core::Env::detect() else {
        eprintln!("HOME tidak diketahui / HOME is unknown");
        return 2.into();
    };
    language::start(&env);
    let args = cli::parse();
    let result = match args.command {
        None => gui::run(env, args.at_login).map_err(|e| e.to_string()),
        Some(c) => cli::run(env, c),
    };
    match result {
        Ok(()) => 0.into(),
        Err(e) => {
            eprintln!("{}: {e}", sapu_core::lang::t("Gagal", "Failed"));
            1.into()
        }
    }
}
