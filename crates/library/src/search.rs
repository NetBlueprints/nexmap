//! Finding things by what they are called, across every project.

use std::collections::HashMap;

use nexmap_model::Id;
use rusqlite::{Connection, params};

use crate::{Error, Library, MatchKind, Result, SearchHit, schema};

const MAX_WORDS: usize = 12;
const MAX_WORD: usize = 100;

/// One searchable thing.
#[derive(PartialEq)]
pub(crate) struct Item {
    pub kind: MatchKind,
    /// Empty for the project itself.
    pub object: String,
    pub name: String,
    pub detail: String,
}

/// Makes the index hold exactly `items` for these kinds of a project. Only
/// differences are written, so saving a large design stays quick.
pub(crate) fn sync(conn: &Connection, project: &Id, kinds: &[MatchKind], items: Vec<Item>) -> Result<()> {
    let mut wanted: HashMap<(&'static str, String), Item> =
        items.into_iter().map(|i| ((i.kind.word(), i.object.clone()), i)).collect();
    let mut gone = Vec::new();
    for kind in kinds {
        let mut all = conn.prepare_cached(
            "SELECT id, object_id, name, detail FROM search_items WHERE project_id = ?1 AND kind = ?2",
        )?;
        let mut rows = all.query(params![project.as_str(), kind.word()])?;
        while let Some(row) = rows.next()? {
            let key = (kind.word(), row.get(1)?);
            let same = wanted.get(&key).is_some_and(|i| {
                row.get_ref(2).and_then(|v| Ok(v.as_str()? == i.name)).unwrap_or(false)
                    && row.get_ref(3).and_then(|v| Ok(v.as_str()? == i.detail)).unwrap_or(false)
            });
            if same {
                wanted.remove(&key);
            } else {
                gone.push(row.get::<_, i64>(0)?);
            }
        }
    }
    let mut remove = conn.prepare_cached("DELETE FROM search_items WHERE id = ?1")?;
    for id in gone {
        remove.execute([id])?;
    }
    let mut add = conn.prepare_cached(
        "INSERT INTO search_items (project_id, kind, object_id, name, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for i in wanted.values() {
        add.execute(params![project.as_str(), i.kind.word(), i.object, i.name, i.detail])?;
    }
    Ok(())
}

/// Every word must match the start of a word. Quoted, so nothing typed is query syntax.
fn query(words: &[String]) -> String {
    words.iter().map(|w| format!("\"{}\"*", w.replace('"', "\"\""))).collect::<Vec<_>>().join(" AND ")
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.chars().filter(|c| *c != '\0').take(MAX_WORD).collect::<String>())
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .take(MAX_WORDS)
        .collect()
}

impl Library {
    /// Finds projects, notes, tags, tasks, devices, racks and subnets, best match first.
    ///
    /// All the words typed must be in one of them. Part of an address or serial
    /// matches from its start: `10.0.` or `FDO21`. What is in the trash is left out,
    /// and so are the contents of protected projects.
    pub fn search(&mut self, text: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let words = words(text);
        if words.is_empty() {
            return Ok(Vec::new());
        }
        match self.run_search(&words, limit) {
            // The index can always be made again from the rows it covers.
            Err(Error::CatalogueDamaged) => {
                self.conn.execute_batch("INSERT INTO search(search) VALUES ('rebuild')")?;
                self.run_search(&words, limit)
            }
            result => result,
        }
    }

    fn run_search(&self, words: &[String], limit: usize) -> Result<Vec<SearchHit>> {
        let mut find = self.conn.prepare_cached(
            "SELECT i.project_id, p.name, i.kind, i.object_id, i.name, i.detail
             FROM search JOIN search_items i ON i.id = search.rowid JOIN projects p ON p.id = i.project_id
             WHERE search MATCH ?1 AND p.trashed_at IS NULL ORDER BY search.rank LIMIT ?2",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut rows = find.query(params![query(words), limit])?;
        let mut hits = Vec::new();
        while let Some(r) = rows.next()? {
            let object: String = r.get(3)?;
            let (title, detail): (String, String) = (r.get(4)?, r.get(5)?);
            hits.push(SearchHit {
                project: r.get::<_, String>(0)?.into(),
                project_name: r.get(1)?,
                kind: MatchKind::from_word(&r.get::<_, String>(2)?),
                object: (!object.is_empty()).then(|| object.into()),
                detail: matched(&title, &detail, words),
                title,
            });
        }
        Ok(hits)
    }

    /// Rewrites the catalogue without anything that was deleted, now or at the next start.
    pub(crate) fn scrub(&mut self) -> Result<()> {
        schema::scrub(&self.conn)?;
        self.conn.execute("DELETE FROM chores WHERE name = 'scrub'", [])?;
        Ok(())
    }
}

/// The line of `detail` to show: the first holding a word the title does not.
fn matched(title: &str, detail: &str, words: &[String]) -> Option<String> {
    let title = title.to_lowercase();
    let missing: Vec<String> =
        words.iter().map(|w| w.to_lowercase()).filter(|w| !title.contains(w)).collect();
    if missing.is_empty() {
        return None;
    }
    let holds = |line: &&str| {
        let line = line.to_lowercase();
        missing.iter().any(|w| line.contains(w))
    };
    let line = detail.lines().find(holds).or_else(|| detail.lines().next())?;
    Some(line.chars().take(200).collect())
}
