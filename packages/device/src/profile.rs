//! What the app remembers between starts, besides secrets.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// The address of the server, without a slash at the end of its path.
    pub server: Option<Url>,
}

pub struct ProfileFile {
    path: PathBuf,
}

impl ProfileFile {
    pub fn new(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        }
        Ok(Self {
            path: folder.join("device.json"),
        })
    }

    pub fn read(&self) -> io::Result<Profile> {
        match fs::read(&self.path) {
            Ok(content) => serde_json::from_slice(&content)
                .map_err(|error| io::Error::new(ErrorKind::InvalidData, error)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Profile::default()),
            Err(error) => Err(error),
        }
    }

    /// Replaces the file as a whole, so a crash leaves the old one or the new one.
    pub fn write(&self, profile: &Profile) -> io::Result<()> {
        let part = self.path.with_extension("part");
        let mut file = File::create(&part)?;
        file.write_all(&serde_json::to_vec(profile)?)?;
        file.sync_all()?;
        fs::rename(part, &self.path)
    }
}
