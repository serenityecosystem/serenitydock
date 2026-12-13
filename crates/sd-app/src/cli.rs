//! Command-line flags. Kept tiny on purpose; no parser dependency.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Normal start.
    Run,
    /// Start-up without any window: load settings, open the log, exit.
    Headless,
    /// Load and validate the settings file, print the result, exit.
    CheckConfig,
    /// Print the resolved config and log locations, exit.
    Paths,
    /// Put the Windows taskbar back after a run that could not do it itself.
    RestoreTaskbar,
    /// Register the hardware helper's scheduled task (asks for admin once).
    InstallHelper,
    UninstallHelper,
    Version,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgError(pub String);

pub const USAGE: &str = "\
Usage: serenitydock [OPTION]

  --headless       run start-up checks without showing any window, then exit
  --check-config   validate config.toml and report what was fixed
  --paths          show where settings and logs are stored
  --restore-taskbar  put the Windows taskbar back if a previous run left it hidden
  --install-helper   set up the hardware helper (CPU temperature, fans, power)
  --uninstall-helper remove the hardware helper's scheduled task
  --version        print the version
  --help           show this text
";

pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Command, ArgError> {
    let mut command = Command::Run;
    for arg in args {
        let next = match arg.as_str() {
            "--check-config" => Command::CheckConfig,
            "--headless" => Command::Headless,
            "--paths" => Command::Paths,
            "--restore-taskbar" => Command::RestoreTaskbar,
            "--install-helper" => Command::InstallHelper,
            "--uninstall-helper" => Command::UninstallHelper,
            "--version" | "-V" => Command::Version,
            "--help" | "-h" | "/?" => Command::Help,
            other => return Err(ArgError(format!("unknown option '{other}'"))),
        };
        if command != Command::Run {
            return Err(ArgError("only one option at a time".into()));
        }
        command = next;
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Command, ArgError> {
        parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_args_runs() {
        assert_eq!(p(&[]), Ok(Command::Run));
    }

    #[test]
    fn known_flags() {
        assert_eq!(p(&["--check-config"]), Ok(Command::CheckConfig));
        assert_eq!(p(&["--paths"]), Ok(Command::Paths));
        assert_eq!(p(&["--headless"]), Ok(Command::Headless));
        assert_eq!(p(&["--restore-taskbar"]), Ok(Command::RestoreTaskbar));
        assert_eq!(p(&["--install-helper"]), Ok(Command::InstallHelper));
        assert_eq!(p(&["--uninstall-helper"]), Ok(Command::UninstallHelper));
        assert_eq!(p(&["-V"]), Ok(Command::Version));
        assert_eq!(p(&["/?"]), Ok(Command::Help));
    }

    #[test]
    fn rejects_unknown_and_combined() {
        assert!(p(&["--frobnicate"]).is_err());
        assert!(p(&["--paths", "--version"]).is_err());
    }
}
