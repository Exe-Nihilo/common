//! What Sanctum's programs have in common: drawing, Windows calls and file
//! operations.

pub mod ambience;
pub mod desks;
pub mod fileops;
pub mod gfx;
pub mod keys;
pub mod lens;
pub mod magnify;
pub mod media;
pub mod net;
pub mod notice;
pub mod sound;
pub mod symbols;
pub mod toasts;
pub mod win;

/// What the user chose in Sanctum for "terminal", "editor" and so on: (name,
/// what to open). For Sanctum's other programs.
pub fn default_app(role: &str) -> Option<(String, String)> {
    let dir = std::env::var_os("SANCTUM_CONFIG").map(std::path::PathBuf::from).unwrap_or_else(|| theme::home().join(".config").join("sanctum"));
    let j = theme::json::Json::parse(std::fs::read_to_string(dir.join("config.json")).ok()?.trim_start_matches('\u{feff}'))?;
    let app = j.get("default_apps").get(role);
    let open = app.get("open").str().filter(|o| !o.is_empty())?;
    Some((app.get("name").str().unwrap_or(open).to_owned(), open.to_owned()))
}

/// One of our programs, wherever this one was built: each has its repository
/// next to the others. Also looks in this program's own folder.
pub fn program(name: &str) -> Option<std::path::PathBuf> {
    let me = std::env::current_exe().ok()?;
    let file = format!("{}.exe", name.to_lowercase());
    let built = me.ancestors().skip(1).map(|a| a.join(name).join("target\\release").join(&file));
    built.chain([me.with_file_name(&file)]).find(|p| p.is_file())
}
