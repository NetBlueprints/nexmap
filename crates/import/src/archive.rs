//! Chosen parts of an untrusted ZIP file.
//!
//! The sizes written in a ZIP are the author's claims. Parts are unpacked through
//! a budget and abandoned the moment they pass it, so a bomb costs little. Names
//! are only compared, never used as paths.

use std::{
    collections::HashMap,
    io::{Cursor, Read},
};

use zip::{ZipArchive, result::ZipError};

use crate::{ImportError, limits};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Budget {
    pub parts: usize,
    pub part_bytes: u64,
    pub total_bytes: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            parts: limits::MAX_PARTS,
            part_bytes: limits::MAX_PART_BYTES,
            total_bytes: limits::MAX_UNPACKED_BYTES,
        }
    }
}

pub(crate) struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    names: HashMap<String, usize>,
    budget: Budget,
    left: u64,
}

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8], budget: Budget) -> Result<Self, ImportError> {
        let zip = ZipArchive::new(Cursor::new(bytes)).map_err(refusal)?;
        if zip.len() > budget.parts {
            return Err(ImportError::TooManyParts { limit: budget.parts });
        }
        let mut names = HashMap::new();
        for (index, name) in zip.file_names_raw().enumerate() {
            // Some writers use "\". The first of two equal names wins.
            names.entry(String::from_utf8_lossy(name).replace('\\', "/")).or_insert(index);
        }
        Ok(Self { zip, names, budget, left: budget.total_bytes })
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    /// The bytes of a part, or `None` when there is no such part.
    pub fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, ImportError> {
        let Some(&index) = self.names.get(name) else { return Ok(None) };
        let part = self.zip.by_index(index).map_err(refusal)?;
        let allowed = self.budget.part_bytes.min(self.left);
        let mut bytes = Vec::new();
        let read = part.take(allowed + 1).read_to_end(&mut bytes);
        if bytes.len() as u64 > allowed {
            let limit = if allowed == self.budget.part_bytes { allowed } else { self.budget.total_bytes };
            return Err(ImportError::UnpacksTooBig { megabytes: limit.div_ceil(1024 * 1024) });
        }
        read.map_err(|_| ImportError::BadArchive)?;
        self.left -= bytes.len() as u64;
        Ok(Some(bytes))
    }
}

fn refusal(error: ZipError) -> ImportError {
    match error {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) | ZipError::InvalidPassword => {
            ImportError::Encrypted
        }
        ZipError::CompressionMethodNotSupported(_) | ZipError::UnsupportedArchive(_) => {
            ImportError::UnknownCompression
        }
        _ => ImportError::BadArchive,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    fn pack(names: &[&str], size: usize) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in names {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(&vec![0; size]).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    const BUDGET: Budget = Budget { parts: 3, part_bytes: 1_000_000, total_bytes: 2_000_000 };

    #[test]
    fn everything_read_counts_against_one_budget() {
        let bytes = pack(&["a", "b", "c"], 900_000);
        let mut archive = Archive::open(&bytes, BUDGET).unwrap();
        assert_eq!(archive.read("a").unwrap().unwrap().len(), 900_000);
        assert_eq!(archive.read("b").unwrap().unwrap().len(), 900_000);
        assert_eq!(archive.read("c").unwrap_err(), ImportError::UnpacksTooBig { megabytes: 2 });
        assert_eq!(archive.read("missing").unwrap(), None);
    }

    #[test]
    fn one_part_and_the_number_of_parts_are_limited_too() {
        let bytes = pack(&["a"], 1_000_001);
        let mut archive = Archive::open(&bytes, BUDGET).unwrap();
        assert_eq!(archive.read("a").unwrap_err(), ImportError::UnpacksTooBig { megabytes: 1 });
        let many = Archive::open(&pack(&["a", "b", "c", "d"], 1), BUDGET).err();
        assert_eq!(many, Some(ImportError::TooManyParts { limit: 3 }));
    }
}
