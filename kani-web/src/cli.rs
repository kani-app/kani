const HELP: &str = "\
Kani, a self-hosted manga library server

Usage: kani-web [OPTIONS]

Without options, starts the server. Settings such as KANI_DATA_DIR and KANI_BIND are read from
environment variables.

Options:
  -h, --help                       Print this help
  -V, --version                    Print the version
      --reset-two-factor USERNAME  Switch off two-factor authentication for a locked-out user";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Serve,
    Print(String),
    ResetTwoFactor(String),
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    match args.next().as_deref() {
        None => Ok(Command::Serve),
        Some("-h" | "--help") => Ok(Command::Print(HELP.into())),
        Some("-V" | "--version") => Ok(Command::Print(format!("kani-web {}", crate::KANI_VERSION))),
        Some("--reset-two-factor") => match args.next() {
            Some(username) => Ok(Command::ResetTwoFactor(username)),
            None => Err("--reset-two-factor needs a username.".into()),
        },
        Some(other) => Err(format!(
            "Unknown argument '{other}'. Run 'kani-web --help' for usage."
        )),
    }
}
