mod app;
mod editor;
mod file_document;
mod filetype;
mod highlight;
mod ipc;
mod library_preview;
mod live;
mod markdown;
mod paint;
mod recovery;
mod store;
mod theme;
mod vim;

pub const DISPLAY_VERSION: &str = env!("KNAVE_DISPLAY_VERSION");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CliAction {
    OpenFiles,
    PrintVersion,
    PrintHelp,
}

fn classify_args(args: &[std::ffi::OsString]) -> CliAction {
    match args {
        [only] if only == "--version" || only == "-V" => CliAction::PrintVersion,
        [only] if only == "--help" || only == "-h" => CliAction::PrintHelp,
        _ => CliAction::OpenFiles,
    }
}

pub use knave_app::AppResult;
fn main() -> AppResult {
    let raw_args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match classify_args(&raw_args) {
        CliAction::PrintVersion => {
            println!("knave-notepad {DISPLAY_VERSION}");
            return Ok(());
        }
        CliAction::PrintHelp => {
            println!("usage: knave-notepad [--version] [--help] [--] [FILE...]");
            return Ok(());
        }
        CliAction::OpenFiles => {}
    }

    let dirs = directories::BaseDirs::new().ok_or("Could not find the user's home directory")?;
    let data = dirs.data_dir().join("knave-notepad");
    let config = dirs.config_dir().join("knave-notepad");
    let socket = ipc::socket_path(&data);
    let mut arguments = raw_args.into_iter().peekable();
    if arguments.peek().is_some_and(|argument| argument == "--") {
        arguments.next();
    }
    let paths = arguments
        .map(std::path::absolute)
        .collect::<std::io::Result<Vec<_>>>()?;
    let storage = match store::Storage::open(data, config) {
        Ok(storage) => storage,
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
            return Ok(ipc::forward(&socket, &paths)?);
        }
        Err(error) => return Err(error.into()),
    };
    let server = ipc::Server::bind(socket)?;
    let mut notepad = app::Notes::new(storage)?;
    for path in paths {
        notepad.open_cli_file(&path)?;
    }
    let state = dirs
        .state_dir()
        .unwrap_or(dirs.data_dir())
        .join("knave-notepad");
    notepad.set_recovery(recovery::Recovery::new(&state)?)?;
    notepad.set_server(server);
    notepad.set_grammars(dirs.cache_dir().join("knave-notepad/grammars"));
    let options = knave_app::WindowOptions::new("Notes", [1000.0, 720.0])
        .min_size([640.0, 480.0])
        .app_id("knave-notepad")
        .theme_provider(std::sync::Arc::new(theme::KnaveConfigTheme));
    knave_app::run_with_options(options, notepad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn cli_version_and_help_do_not_break_file_opening() {
        assert_eq!(classify_args(&[]), CliAction::OpenFiles);
        assert_eq!(
            classify_args(&[OsString::from("--version")]),
            CliAction::PrintVersion
        );
        assert_eq!(
            classify_args(&[OsString::from("-V")]),
            CliAction::PrintVersion
        );
        assert_eq!(
            classify_args(&[OsString::from("--help")]),
            CliAction::PrintHelp
        );
        assert_eq!(
            classify_args(&[OsString::from("--"), OsString::from("--version")]),
            CliAction::OpenFiles
        );
        assert_eq!(
            classify_args(&[OsString::from("notes.md")]),
            CliAction::OpenFiles
        );
    }
}
