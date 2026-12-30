//! Makes the key for updates and signs releases with it.
//!
//!     sign new <key file>                     makes a key, prints the public one
//!     sign <key file> <program.exe> <version> writes update.txt next to the program

#[cfg(windows)]
fn main() -> Result<(), String> {
    use std::{fs, io::Write, path::Path};
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new", file] => {
            let key = update::crypto::new_key()?;
            // Never over another key: programs out there only know that one.
            let mut f = fs::OpenOptions::new().write(true).create_new(true).open(file).map_err(|e| format!("{file}: {e}"))?;
            f.write_all(update::key_text(&key).as_bytes()).map_err(|e| e.to_string())?;
            println!("Keep {file} secret and make a copy: without it there are no more updates.\nThe public key, for the program:\n{}", update::key_text(&key[..64]));
        }
        [file, program, version] => {
            let key = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            let key = update::key_bytes(&key).ok_or("This is not a key file")?;
            let path = Path::new(program);
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let text = update::list(&key, &name, version, &fs::read(path).map_err(|e| format!("{program}: {e}"))?)?;
            let list = path.with_file_name(update::LIST);
            fs::write(&list, text).map_err(|e| e.to_string())?;
            println!("Wrote {} for {name} {version}. Upload both to the release v{version}.", list.display());
        }
        _ => return Err("sign new <key file>, or sign <key file> <program.exe> <version>".into()),
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Only on Windows");
}
