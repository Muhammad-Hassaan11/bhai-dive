use super::State;
use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub struct Store {
    pub root: PathBuf,
    _exclusive: File,
}

impl Store {
    pub fn open(root: &Path) -> Result<(Self, State)> {
        fs::create_dir_all(root)?;
        let root = root.canonicalize()?;
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("session.lock"))?;
        file.try_lock()
            .context("Cannot lock this workspace. Close any other Bhai session first")?;
        let store = Self {
            root,
            _exclusive: file,
        };
        let path = store.root.join("session.json");
        let mut state = if path.try_exists()? {
            serde_json::from_reader::<_, State>(File::open(path)?)
                .context("Unreadable checkpoint. Original file left untouched")?
        } else {
            State::default()
        };
        ensure!(state.version == 1, "Unsupported checkpoint version");
        if state.current().is_some() {
            state.hold = true;
            store.save(&state)?;
        }
        Ok((store, state))
    }

    pub fn save(&self, state: &State) -> Result<()> {
        let mut tmp = NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer_pretty(tmp.as_file_mut(), state)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.root.join("session.json"))?;
        Ok(())
    }
}
