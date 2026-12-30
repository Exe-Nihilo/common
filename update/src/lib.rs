//! Updates for our programs from their releases on GitHub.
//!
//! A release has the program, such as `grimoire.exe`, and `update.txt`, which
//! names the version and the program's checksum and is signed. Nothing is
//! installed unless the signature fits the key built into the program, so
//! someone who can change the release still can't get their own code installed.

#[cfg(windows)]
pub mod crypto;
mod updates;
pub use updates::{News, State, Updates};

/// A program that can be updated.
#[derive(Clone, Debug)]
pub struct App {
    /// Of the file, without ".exe".
    pub name: String,
    /// The version that runs.
    pub version: String,
    /// `https://github.com/someone/something`
    pub site: String,
    /// The public key, as `sign new` prints it.
    pub key: String,
}

/// A newer version whose signature was right.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    size: usize,
    sha256: Vec<u8>,
}

pub const LIST: &str = "update.txt";
const FIRST: &str = "update 1";
const LARGEST: usize = 500 << 20;

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim().as_bytes();
    let digit = |b: u8| (b as char).to_digit(16);
    s.len().is_multiple_of(2).then(|| s.chunks(2).map(|p| Some((digit(p[0])? * 16 + digit(p[1])?) as u8)).collect())?
}

/// Exactly three numbers, so "v1.2.3" and "1.2.3-beta" are none.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let v: Vec<u32> = version.split('.').map(|n| n.bytes().all(|b| b.is_ascii_digit()).then(|| n.parse().ok())?).collect::<Option<_>>()?;
    v.try_into().ok()
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        fs,
        io::{Read, Write},
        os::windows::{fs::OpenOptionsExt, process::CommandExt},
        path::{Path, PathBuf},
        process::{Command, Stdio},
        time::Duration,
    };

    /// The text of `update.txt` for a program.
    pub fn list(key: &[u8], name: &str, version: &str, program: &[u8]) -> Result<String, String> {
        numbers(version).ok_or("A version is three numbers, such as 1.2.0")?;
        let text = format!("{FIRST}\napp {name}\nversion {version}\nsize {}\nsha256 {}\n", program.len(), hex(&crypto::sha256(program)?));
        let signature = hex(&crypto::sign(key, text.as_bytes())?);
        Ok(format!("{text}signature {signature}\n"))
    }

    /// What a list says, if it is signed and about this program.
    pub fn read(app: &App, text: &str) -> Result<Release, String> {
        let wrong = || "The update has a wrong signature, so it was not used".to_owned();
        let (signed, signature) = text.split_once("signature ").ok_or_else(wrong)?;
        let (key, signature) = (unhex(&app.key).filter(|k| k.len() == 64).ok_or("This version has no key for updates")?, unhex(signature).ok_or_else(wrong)?);
        if !crypto::verify(&key, signed.as_bytes(), &signature) {
            return Err(wrong());
        }
        let mut lines = signed.lines();
        if lines.next() != Some(FIRST) {
            return Err("The update is of a kind this version doesn't know".into());
        }
        let mut next = |name: &str| lines.next().and_then(|l| l.strip_prefix(name)?.strip_prefix(' ')).ok_or("The update can't be read");
        if next("app")? != app.name {
            return Err("The update is for another program".into());
        }
        let r = Release { version: next("version")?.into(), size: next("size")?.parse().map_err(|_| "The update can't be read")?, sha256: unhex(next("sha256")?).ok_or("The update can't be read")? };
        numbers(&r.version).ok_or("The update can't be read")?;
        Ok(r)
    }

    /// At most `most` bytes from an address.
    fn get(url: &str, most: usize, seconds: u32) -> Result<Vec<u8>, String> {
        // Without encryption only from this computer, to try things out.
        let local = cfg!(debug_assertions) && url.starts_with("http://127.0.0.1:");
        let kind = if local { "=http" } else { "=https" };
        let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\curl.exe");
        let mut c = Command::new(curl)
            // First, or a file of the user's could change the rest.
            .args(["-q", "--silent", "--show-error", "--fail", "--location", "--max-redirs", "5", "--proto", kind, "--proto-redir", kind])
            .args(["--connect-timeout", "15", "--speed-limit", "500", "--speed-time", "30", "--max-time", &seconds.to_string(), "--", url])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Can't download: {e}"))?;
        let mut data = vec![];
        let read = c.stdout.take().unwrap().take(most as u64 + 1).read_to_end(&mut data);
        if data.len() > most {
            let _ = c.kill();
            let _ = c.wait();
            return Err("The download is larger than it should be".into());
        }
        let out = c.wait_with_output().map_err(|e| e.to_string())?;
        read.map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(data);
        }
        let e = String::from_utf8_lossy(&out.stderr);
        Err(format!("Can't download: {}", e.trim().trim_start_matches("curl: ")))
    }

    /// The newest release, if it is newer than what runs. Takes a while.
    pub fn check(app: &App) -> Result<Option<Release>, String> {
        let text = get(&format!("{}/releases/latest/download/{LIST}", app.site), 4096, 60)?;
        let r = read(app, &String::from_utf8(text).map_err(|_| "The update can't be read")?)?;
        Ok((numbers(&r.version) > numbers(&app.version)).then_some(r))
    }

    /// Downloads a release and puts it in the place of `exe`. What runs goes on
    /// running; the new version is there the next time it is started.
    pub fn install(app: &App, r: &Release, exe: &Path) -> Result<(), String> {
        if r.size > LARGEST {
            return Err("The update is too large".into());
        }
        let data = get(&format!("{}/releases/download/v{}/{}.exe", app.site, r.version, app.name), r.size, 1800)?;
        if data.len() != r.size || crypto::sha256(&data)?[..] != r.sha256[..] {
            return Err("The download is damaged, so it was not used".into());
        }
        place(exe, &data)
    }

    fn beside(exe: &Path, ending: &str) -> PathBuf {
        let mut p = exe.as_os_str().to_owned();
        p.push(ending);
        p.into()
    }

    fn olds(exe: &Path) -> impl Iterator<Item = PathBuf> {
        (0..20).map(|n| beside(exe, &format!(".old{n}")))
    }

    /// Puts a program in the place of `exe`, all of it or nothing. Windows
    /// doesn't let a running program be overwritten, but renamed.
    pub fn place(exe: &Path, data: &[u8]) -> Result<(), String> {
        let why = |e: std::io::Error| format!("Can't replace {}: {e}", exe.display());
        let part = beside(exe, ".part");
        // Nobody else can open it, which also keeps two windows apart.
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(&part).map_err(why)?;
        let written = f.write_all(data).and_then(|_| f.sync_all());
        drop(f);
        let done = written.map_err(why).and_then(|_| {
            let old = olds(exe).find(|p| fs::remove_file(p).is_ok() || !p.exists()).ok_or("Too many old versions are still running")?;
            fs::rename(exe, &old).map_err(why)?;
            // A virus scanner may hold the new file for a moment.
            let mut moved = fs::rename(&part, exe);
            for _ in 0..20 {
                if moved.is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
                moved = fs::rename(&part, exe);
            }
            moved.map_err(|e| match fs::rename(&old, exe) {
                Ok(()) => why(e),
                Err(_) => format!("{}. The old version is now called {}", why(e), old.display()),
            })
        });
        if done.is_err() {
            let _ = fs::remove_file(part);
        }
        done
    }

    /// Removes old versions that nothing uses any more.
    pub fn clean(exe: &Path) {
        for p in olds(exe) {
            let _ = fs::remove_file(p);
        }
    }

    /// Whether Cargo built it here, so that updating it is Cargo's business.
    pub fn from_source(exe: &Path) -> bool {
        exe.ancestors().skip(1).any(|d| d.join("CACHEDIR.TAG").exists())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{
            net::TcpListener,
            sync::{Arc, Mutex},
        };

        type Files = Arc<Mutex<Vec<(String, Vec<u8>, usize)>>>;

        /// Serves files by the end of their address. The number is how many
        /// bytes to promise on top of what is sent.
        fn server(files: Files) -> String {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let site = format!("http://{}", l.local_addr().unwrap());
            std::thread::spawn(move || {
                for mut s in l.incoming().flatten() {
                    let mut b = vec![];
                    while !b.ends_with(b"\r\n\r\n") {
                        let mut one = [0];
                        if s.read(&mut one).unwrap_or(0) == 0 {
                            break;
                        }
                        b.push(one[0]);
                    }
                    let path = String::from_utf8_lossy(&b).split(' ').nth(1).unwrap_or("").to_owned();
                    match files.lock().unwrap().iter().find(|f| path == f.0) {
                        Some((_, data, more)) => {
                            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len() + more);
                            let _ = s.write_all(data);
                        }
                        None => {
                            let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        }
                    }
                }
            });
            site
        }

        struct Rig {
            app: App,
            key: Vec<u8>,
            files: Files,
            exe: PathBuf,
        }

        impl Rig {
            fn new(name: &str) -> Self {
                let dir = std::env::temp_dir().join(format!("update-{name}-{}", std::process::id()));
                let _ = fs::remove_dir_all(&dir);
                fs::create_dir_all(&dir).unwrap();
                let (key, files) = (crypto::new_key().unwrap(), Files::default());
                let exe = dir.join("thing.exe");
                fs::write(&exe, "old").unwrap();
                Self { app: App { name: "thing".into(), version: "0.9.0".into(), site: server(files.clone()), key: hex(&key[..64]) }, key, files, exe }
            }
            fn publish(&self, list: String, version: &str, program: &[u8], more: usize) {
                *self.files.lock().unwrap() = vec![("/releases/latest/download/update.txt".into(), list.into_bytes(), 0), (format!("/releases/download/v{version}/thing.exe"), program.into(), more)];
            }
            fn names(&self) -> Vec<String> {
                let mut v: Vec<_> = fs::read_dir(self.exe.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
                v.sort();
                v
            }
        }

        impl Drop for Rig {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(self.exe.parent().unwrap());
            }
        }

        #[test]
        fn known_checksum() {
            assert_eq!(hex(&crypto::sha256(b"abc").unwrap()), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        }

        #[test]
        fn an_update_is_found_and_installed() {
            let r = Rig::new("good");
            assert!(check(&r.app).unwrap_err().contains("404"));
            r.publish(list(&r.key, "thing", "0.10.0", b"new").unwrap(), "0.10.0", b"new", 0);
            let found = check(&r.app).unwrap().unwrap();
            assert_eq!(found.version, "0.10.0");
            install(&r.app, &found, &r.exe).unwrap();
            assert_eq!(fs::read(&r.exe).unwrap(), b"new");
            assert_eq!(r.names(), ["thing.exe", "thing.exe.old0"]);
            clean(&r.exe);
            assert_eq!(r.names(), ["thing.exe"]);
            // Neither the same version again nor an older one.
            for v in ["0.10.0", "1.0.0"] {
                assert_eq!(check(&App { version: v.into(), ..r.app.clone() }).unwrap(), None);
            }
        }

        #[test]
        fn a_program_is_told_step_by_step() {
            let r = Rig::new("steps");
            let mut u = Updates::new(r.app.clone(), r.exe.parent().unwrap().into());
            // The tests themselves were built here.
            assert!(!u.possible());
            u.start(true);
            assert_eq!(u.state, State::None);
            u.exe = r.exe.clone();
            let wait = |u: &mut Updates| {
                for _ in 0..200 {
                    if let Some(n) = u.poll() {
                        return Some(n);
                    }
                    if u.state == State::None {
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                panic!("no answer");
            };
            // Nothing is there yet: only of interest to someone who asked.
            u.start(true);
            assert_eq!(wait(&mut u), None);
            u.look(true);
            assert!(matches!(wait(&mut u), Some(News::Failed(_))));
            assert!(!u.stamp.exists());
            r.publish(list(&r.key, "thing", "1.0.0", b"new").unwrap(), "1.0.0", b"bad", 0);
            u.start(false);
            assert_eq!(u.state, State::None);
            u.start(true);
            assert_eq!(wait(&mut u), Some(News::Found("1.0.0".into())));
            u.install();
            assert!(matches!(wait(&mut u), Some(News::Failed(_))) && matches!(u.state, State::Found(_)));
            r.publish(list(&r.key, "thing", "1.0.0", b"new").unwrap(), "1.0.0", b"new", 0);
            u.install();
            assert_eq!(wait(&mut u), Some(News::Installed("1.0.0".into())));
            assert_eq!(fs::read(&r.exe).unwrap(), b"new");
            // The new version finds nothing, and doesn't look again today.
            let mut u = Updates::new(App { version: "1.0.0".into(), ..r.app.clone() }, r.exe.parent().unwrap().into());
            u.exe = r.exe.clone();
            u.look(true);
            assert_eq!(wait(&mut u), Some(News::Newest));
            u.start(true);
            assert_eq!(u.state, State::None);
        }

        #[test]
        fn a_changed_list_is_refused() {
            let r = Rig::new("list");
            let good = list(&r.key, "thing", "1.0.0", b"new").unwrap();
            let (other, twice) = (crypto::new_key().unwrap(), format!("{good}{good}"));
            for bad in [good.replace("1.0.0", "2.0.0"), good.replace("app thing", "app other"), list(&other, "thing", "1.0.0", b"new").unwrap(), good[..good.len() - 10].into(), good.split("signature").next().unwrap().into(), String::new(), twice] {
                r.publish(bad.clone(), "1.0.0", b"new", 0);
                assert!(check(&r.app).is_err(), "{bad}");
            }
            // Signed by us, but for another program of ours.
            r.publish(list(&r.key, "other", "1.0.0", b"new").unwrap(), "1.0.0", b"new", 0);
            assert!(check(&r.app).unwrap_err().contains("another program"));
            r.publish(good, "1.0.0", b"new", 0);
            assert!(check(&r.app).unwrap().is_some());
            assert!(check(&App { key: String::new(), ..r.app.clone() }).is_err());
        }

        #[test]
        fn a_bad_download_changes_nothing() {
            let r = Rig::new("download");
            let good = list(&r.key, "thing", "1.0.0", b"new program").unwrap();
            // Another program of the same size, half of it, a connection that
            // ends early, and more than was promised.
            for (data, more) in [(&b"bad program"[..], 0), (b"new", 0), (b"new", 8), (b"new program and more", 0)] {
                r.publish(good.clone(), "1.0.0", data, more);
                let found = check(&r.app).unwrap().unwrap();
                assert!(install(&r.app, &found, &r.exe).is_err());
                assert_eq!((fs::read(&r.exe).unwrap(), r.names()), (b"old".to_vec(), vec!["thing.exe".to_owned()]));
            }
        }

        #[test]
        fn a_running_program_can_be_replaced() {
            let r = Rig::new("running");
            fs::copy("C:/Windows/System32/ping.exe", &r.exe).unwrap();
            let mut run = Command::new(&r.exe).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
            place(&r.exe, b"one").unwrap();
            // The first old version still runs, so it stays.
            clean(&r.exe);
            place(&r.exe, b"two").unwrap();
            assert!(run.try_wait().unwrap().is_none());
            assert_eq!((fs::read(&r.exe).unwrap(), r.names().len()), (b"two".to_vec(), 3));
            run.kill().unwrap();
            run.wait().unwrap();
            clean(&r.exe);
            assert_eq!(r.names(), ["thing.exe"]);
        }

        #[test]
        fn a_failed_swap_is_undone() {
            let r = Rig::new("undo");
            // Held by someone else, so it can't be renamed.
            let held = fs::OpenOptions::new().read(true).share_mode(1).open(&r.exe).unwrap();
            assert!(place(&r.exe, b"new").is_err());
            drop(held);
            assert_eq!((fs::read(&r.exe).unwrap(), r.names()), (b"old".to_vec(), vec!["thing.exe".to_owned()]));
        }
    }
}

#[cfg(windows)]
pub use windows::*;

/// Elsewhere programs come from the package manager or from source.
#[cfg(not(windows))]
mod other {
    use super::*;
    use std::path::Path;

    pub fn check(_: &App) -> Result<Option<Release>, String> {
        Err("Updates are only for Windows".into())
    }
    pub fn install(_: &App, _: &Release, _: &Path) -> Result<(), String> {
        Err("Updates are only for Windows".into())
    }
    pub fn place(_: &Path, _: &[u8]) -> Result<(), String> {
        Err("Updates are only for Windows".into())
    }
    pub fn clean(_: &Path) {}
    pub fn from_source(_: &Path) -> bool {
        true
    }
}

#[cfg(not(windows))]
pub use other::*;

/// Keys as text, for `sign`.
pub fn key_text(key: &[u8]) -> String {
    hex(key)
}
pub fn key_bytes(text: &str) -> Option<Vec<u8>> {
    unhex(text).filter(|k| k.len() == 96)
}
