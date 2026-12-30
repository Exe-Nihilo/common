//! What a program does about updates while it runs. It asks `poll` a few times
//! a second; everything slow happens on other threads.

use crate::{App, Release, check, clean, from_source, install};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, SystemTime},
};

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    None,
    Looking,
    Found(Release),
    Installing(Release),
    /// This version is there the next time the program starts.
    Installed(String),
}

/// Something to tell the person.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Found(String),
    Newest,
    Installed(String),
    Failed(String),
}

enum Done {
    /// Whether someone asked for it, and what was found.
    Looked(bool, Result<Option<Release>, String>),
    Installed(Release, Result<(), String>),
}

pub struct Updates {
    pub state: State,
    app: App,
    pub(crate) exe: PathBuf,
    /// Written when there was nothing new. A version that waits to be installed
    /// is looked up at every start, so that it is offered again.
    pub(crate) stamp: PathBuf,
    to: Sender<Done>,
    from: Receiver<Done>,
}

impl Updates {
    /// `folder` is where the program keeps its settings.
    pub fn new(mut app: App, folder: PathBuf) -> Self {
        // "address key", to try updates out. Never in a finished program.
        if cfg!(debug_assertions)
            && let Some((site, key)) = std::env::var(format!("{}_UPDATES", app.name.to_uppercase())).ok().as_deref().and_then(|v| v.split_once(' '))
        {
            (app.site, app.key) = (site.into(), key.into());
        }
        let (to, from) = channel();
        Self { state: State::None, app, exe: std::env::current_exe().unwrap_or_default(), stamp: folder.join("updates-checked"), to, from }
    }

    /// Whether this copy can be updated: not one that was built here.
    pub fn possible(&self) -> bool {
        cfg!(windows) && !self.app.key.is_empty() && !from_source(&self.exe)
    }

    /// At the start of the program. Looks once a day, if that is wanted.
    pub fn start(&mut self, wanted: bool) {
        if self.possible() {
            clean(&self.exe);
            let age = fs::metadata(&self.stamp).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
            if wanted && age.is_none_or(|a| a > Duration::from_secs(24 * 60 * 60)) {
                self.look(false);
            }
        }
    }

    /// `asked`: someone waits for the answer, so it comes in any case.
    pub fn look(&mut self, asked: bool) {
        if self.possible() && self.state == State::None {
            self.state = State::Looking;
            let (app, to) = (self.app.clone(), self.to.clone());
            std::thread::spawn(move || to.send(Done::Looked(asked, check(&app))));
        }
    }

    /// Installs what was found.
    pub fn install(&mut self) {
        if let State::Found(r) = self.state.clone() {
            self.state = State::Installing(r.clone());
            let (app, exe, to) = (self.app.clone(), self.exe.clone(), self.to.clone());
            std::thread::spawn(move || {
                let done = install(&app, &r, &exe);
                to.send(Done::Installed(r, done))
            });
        }
    }

    pub fn poll(&mut self) -> Option<News> {
        let (state, news) = match self.from.try_recv().ok()? {
            Done::Looked(_, Ok(Some(r))) => (State::Found(r.clone()), Some(News::Found(r.version))),
            Done::Looked(asked, Ok(None)) => {
                let _ = fs::write(&self.stamp, "");
                (State::None, asked.then_some(News::Newest))
            }
            // Being offline is no news at every start.
            Done::Looked(asked, Err(e)) => (State::None, asked.then_some(News::Failed(e))),
            Done::Installed(r, Ok(())) => (State::Installed(r.version.clone()), Some(News::Installed(r.version))),
            Done::Installed(r, Err(e)) => (State::Found(r), Some(News::Failed(e))),
        };
        self.state = state;
        news
    }
}
