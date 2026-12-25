//! ZIP archives, which some banks send their statements in.

use std::io::{Cursor, Read};

use networthdb_core::ports::statement_reader::NamedFile;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{FileError, with_passwords};

const EXTENSIONS: [&str; 4] = ["pdf", "csv", "xlsx", "xls"];
pub(crate) const MAX_FILES: usize = 100;
const MAX_FILE_SIZE: u64 = 50 * 1024 * 1024;
pub(crate) const MAX_TOTAL_SIZE: usize = 200 * 1024 * 1024;

pub type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

/// The statement files, named without their folders.
pub fn members(content: &[u8], passwords: &[String]) -> Result<Vec<NamedFile>, FileError> {
    with_passwords(passwords, |password| {
        let mut archive = open(content)?;
        let names: Vec<String> = names(&archive);
        let mut members: Vec<NamedFile> = Vec::new();
        let mut size = 0;
        for path in names {
            let Some(name) = file_name(&path) else {
                continue;
            };
            if members.len() == MAX_FILES {
                return Err(FileError::TooLarge);
            }
            let content = read(&mut archive, &path, password)?;
            size += content.len();
            if size > MAX_TOTAL_SIZE {
                return Err(FileError::TooLarge);
            }
            members.push(NamedFile {
                name: name.to_owned(),
                content,
            });
        }
        Ok(members)
    })
}

pub fn open(content: &[u8]) -> Result<Archive<'_>, FileError> {
    ZipArchive::new(Cursor::new(content)).map_err(|_| FileError::Broken)
}

pub fn names(archive: &Archive<'_>) -> Vec<String> {
    archive
        .file_names()
        .flatten()
        .map(|name| name.into_owned())
        .collect()
}

pub fn read(archive: &mut Archive<'_>, path: &str, password: &str) -> Result<Vec<u8>, FileError> {
    let index = archive.index_for_name(path).ok_or(FileError::Broken)?;
    let file = if password.is_empty() {
        archive.by_index(index)
    } else {
        archive.by_index_decrypt(index, password.as_bytes())
    };
    let file = file.map_err(|error| match error {
        ZipError::InvalidPassword | ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => {
            FileError::Password
        }
        _ => FileError::Broken,
    })?;
    let mut content = Vec::new();
    // The size in the header can be a lie.
    let read = file.take(MAX_FILE_SIZE + 1).read_to_end(&mut content);
    if content.len() as u64 > MAX_FILE_SIZE {
        return Err(FileError::TooLarge);
    }
    match read {
        Ok(_) => Ok(content),
        // The old encryption accepts one wrong password in 256, whose content is garbage.
        Err(_) if !password.is_empty() => Err(FileError::Password),
        Err(_) => Err(FileError::Broken),
    }
}

/// `None` for what is not a statement, such as the files that macOS adds.
fn file_name(path: &str) -> Option<&str> {
    let hidden = path
        .split(['/', '\\'])
        .any(|part| part.starts_with('.') || part == "__MACOSX");
    let name = path.rsplit(['/', '\\']).next()?;
    let (_, extension) = name.rsplit_once('.')?;
    let is_statement = EXTENSIONS
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known));
    (is_statement && !hidden).then_some(name)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;
    use zip::{AesMode, ZipWriter};

    use super::*;

    fn archive(files: &[(&str, &str)], options: SimpleFileOptions) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            writer.start_file(*name, options).expect("a new file");
            writer.write_all(content.as_bytes()).expect("content");
        }
        writer.finish().expect("an archive").into_inner()
    }

    fn member_names(members: &[NamedFile]) -> Vec<&str> {
        members.iter().map(|member| member.name.as_str()).collect()
    }

    #[test]
    fn opens_archives_with_and_without_a_password() {
        let files = [
            ("2024/June.CSV", "one"),
            ("__MACOSX/June.csv", "no"),
            ("../.hidden.csv", "no"),
            ("notes.txt", "no"),
        ];
        let plain = archive(&files, SimpleFileOptions::default());
        let sealed = archive(
            &files,
            SimpleFileOptions::default().with_aes_encryption(AesMode::Aes256, "example"),
        );
        let passwords = ["other", "example"].map(str::to_owned);
        for content in [&plain, &sealed] {
            let members = members(content, &passwords).expect("opens");
            assert_eq!(member_names(&members), ["June.CSV"]);
            assert_eq!(members[0].content, b"one");
        }
        assert_eq!(
            members(&sealed, &passwords[..1]).err(),
            Some(FileError::Password)
        );
        assert_eq!(members(b"PK", &[]).err(), Some(FileError::Broken));
    }

    #[test]
    fn refuses_an_archive_with_too_many_files() {
        let names: Vec<String> = (0..=MAX_FILES)
            .map(|index| format!("{index}.csv"))
            .collect();
        let files: Vec<_> = names.iter().map(|name| (name.as_str(), "")).collect();
        let content = archive(&files, SimpleFileOptions::default());
        assert_eq!(members(&content, &[]).err(), Some(FileError::TooLarge));
    }
}
