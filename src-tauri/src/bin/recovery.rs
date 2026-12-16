use std::{path::Path, process::ExitCode};

use homebase::{db::Profile, recovery, AppError, ErrorCode, Result};

fn run(arguments: &[String]) -> Result<()> {
    let (path, restore) = match arguments {
        [verb, path] if verb == "snapshot" => (path, None),
        [verb, path, backup, confirmation] if verb == "restore" && confirmation == "--confirm" => {
            (path, Some(backup))
        }
        _ => return Err(AppError::validation("arguments")),
    };
    let root = Path::new(path);
    // Dev profiles use this exact name. Add it under an isolated workspace or
    // temporary directory. The harness cannot be used on a release profile.
    if root.file_name().and_then(|name| name.to_str()) != Some(".homebase-dev")
        || root.symlink_metadata()?.file_type().is_symlink()
    {
        return Err(AppError::new(ErrorCode::Permission));
    }
    let profile = Profile::lock(root)?;
    if let Some(backup) = restore {
        recovery::restore_profile(&profile, Path::new(backup), true)?;
        println!("Restored synthetic Homebase profile.");
    } else {
        println!("{}", recovery::snapshot_profile(&profile)?.display());
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            eprintln!("Usage: recovery snapshot <.homebase-dev> | recovery restore <.homebase-dev> <backup> --confirm");
            ExitCode::FAILURE
        }
    }
}
