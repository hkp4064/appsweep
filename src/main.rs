mod scan;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage:
  appsweep list
  appsweep scan <App name | path.app>
  appsweep remove <App name | path.app> [--include-name-matches]";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    let by_name = args.iter().any(|a| a == "--include-name-matches");
    args.retain(|a| a != "--include-name-matches");

    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?);
    let apps = scan::installed(&["/Applications".into(), home.join("Applications")]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    let (cmd, target) = match args[..] {
        ["list"] => {
            for a in &apps {
                println!("{:<32} {}", a.name, a.id);
            }
            return Ok(());
        }
        [cmd @ ("scan" | "remove"), target] => (cmd, target),
        _ => return Err(USAGE.into()),
    };

    let app = if target.trim_end_matches('/').ends_with(".app") {
        scan::read_app(Path::new(target.trim_end_matches('/')))
    } else {
        apps.iter()
            .find(|a| a.name.eq_ignore_ascii_case(target))
            .and_then(|a| scan::read_app(&a.path))
    }
    .ok_or_else(|| format!("app not found: {target}"))?;

    if let Some(why) = scan::refusal(&app.id) {
        return Err(format!("{}: {why}", app.name));
    }

    let others: Vec<String> = apps.iter().map(|a| a.id.clone()).collect();
    let found = scan::leftovers(&home.join("Library"), &app, &others);

    println!("{} ({})\n", app.name, app.id);
    let mut selected = vec![app.path.clone()];
    println!("  [x] {:>9}  {}", human(scan::size(&app.path)), app.path.display());
    for (path, m) in &found {
        let keep = *m == scan::Match::Name && !by_name;
        let note = if *m == scan::Match::Name { "  (name match)" } else { "" };
        let mark = if keep { ' ' } else { 'x' };
        println!("  [{mark}] {:>9}  {}{note}", human(scan::size(path)), path.display());
        if !keep {
            selected.push(path.clone());
        }
    }

    if cmd == "scan" {
        println!("\nPreview only. Nothing was changed.");
        return Ok(());
    }
    if is_running(&app.path)? {
        return Err(format!("{} is running. Quit it first.", app.name));
    }

    print!("\nMove {} item(s) to the Trash? Type 'yes': ", selected.len());
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer).map_err(|e| e.to_string())?;
    if answer.trim() != "yes" {
        println!("Cancelled.");
        return Ok(());
    }

    let mut failed = 0;
    for path in &selected {
        if let Err(e) = to_trash(path) {
            eprintln!("could not move {}: {e}", path.display());
            // If the app itself cannot be moved, keep its data too.
            if path == &app.path {
                return Err("nothing else was touched".into());
            }
            failed += 1;
        }
    }
    if failed > 0 {
        return Err(format!("{failed} item(s) could not be moved"));
    }
    println!("Done. You can restore items from the Trash.");
    Ok(())
}

/// Fails closed: if the check cannot run, do not remove anything.
fn is_running(app: &Path) -> Result<bool, String> {
    let exe_dir = format!("{}/Contents/MacOS/", app.display());
    // pgrep -f takes a regex, so escape the path.
    let pattern: String = exe_dir
        .chars()
        .flat_map(|c| {
            let esc = "\\.+*?()[]{}^$|".contains(c).then_some('\\');
            esc.into_iter().chain([c])
        })
        .collect();
    let status = Command::new("pgrep")
        .args(["-f", &pattern])
        .stdout(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("cannot check running apps: {e}"))?;
    match status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err("cannot check running apps".into()),
    }
}

#[cfg(target_os = "macos")]
fn to_trash(path: &Path) -> Result<(), trash::Error> {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    // NSFileManager avoids the Finder automation permission prompt.
    let mut ctx = trash::TrashContext::default();
    ctx.set_delete_method(DeleteMethod::NsFileManager);
    ctx.delete(path)
}

#[cfg(not(target_os = "macos"))]
fn to_trash(path: &Path) -> Result<(), trash::Error> {
    trash::delete(path)
}

fn human(bytes: u64) -> String {
    let (mut v, mut unit) = (bytes as f64, 0);
    while v >= 1000.0 && unit < 3 {
        v /= 1000.0;
        unit += 1;
    }
    format!("{v:.1} {}", ["B", "KB", "MB", "GB"][unit])
}
