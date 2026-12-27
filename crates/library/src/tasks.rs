//! Tasks and milestones.

use std::collections::HashMap;

use nexmap_model::{Id, without_secrets};
use rusqlite::{Connection, OptionalExtension, Row, params};
use time::Date;

use crate::{
    ActivityKind, Error, Library, Milestone, Millis, NewTask, Priority, Result, Sight, Task, TaskState, Turn,
    design::tidy_name,
    library::{check_notes, date, date_text, entry, found, id, index_details, log},
    now,
    seal::Sealer,
    watch,
};

/// Tasks a project may hold.
const MAX_TASKS: usize = 10_000;

const TASK: &str = "id, project_id, title, notes, state, priority, due, object_id, created_at, done_at";

/// `None` for a task whose words cannot be read here.
fn read_task(r: &Row, sealer: &Sealer) -> rusqlite::Result<Option<Task>> {
    let task = id(r, 0)?;
    let key = task.as_str();
    let (Some(title), Some(notes)) =
        (sealer.text_out("tasks.title", key, r.get(2)?), sealer.text_out("tasks.notes", key, r.get(3)?))
    else {
        return Ok(None);
    };
    let (notes, watch) = watch::split(notes);
    Ok(Some(Task {
        project: id(r, 1)?,
        title,
        notes,
        watch,
        state: TaskState::from_word(&r.get::<_, String>(4)?),
        priority: Priority::from_word(&r.get::<_, String>(5)?),
        due: date(r, 6)?,
        object: sealer.text_out("tasks.object_id", key, r.get(7)?).map(Id::from),
        created_at: r.get(8)?,
        done_at: r.get(9)?,
        id: task,
    }))
}

fn one_task(conn: &Connection, sealer: &Sealer, project: &Id, task: &Id) -> Result<Option<Task>> {
    let sql = format!("SELECT {TASK} FROM tasks WHERE id = ?1 AND project_id = ?2");
    let found = conn
        .prepare_cached(&sql)?
        .query_row([task.as_str(), project.as_str()], |r| read_task(r, sealer))
        .optional()?;
    Ok(found.flatten())
}

/// Writes a task, and notes in the project's history when it is done. `turn` is what the
/// design has made of it.
fn store_task(conn: &Connection, sealer: &Sealer, task: &Task, turn: Option<Turn>) -> Result<()> {
    let title = tidy_name(&without_secrets(&task.title).0).ok_or(Error::NameNeeded)?;
    let notes = watch::join(&without_secrets(&task.notes).0, task.watch.as_ref());
    check_notes(&notes)?;
    let key = task.id.as_str();
    let done = task.state == TaskState::Done;
    let newly_done: bool = conn
        .prepare_cached("SELECT count(*) FROM tasks WHERE id = ?1 AND state != 'done'")?
        .query_row([key], |r| r.get(0))?
        && done;
    let n = conn
        .prepare_cached(
            "UPDATE tasks SET title = ?3, notes = ?4, object_id = ?5, state = ?6, priority = ?7, due = ?8,
                 done_at = iif(?6 = 'done', ifnull(done_at, ?9), NULL)
             WHERE id = ?1 AND project_id = ?2",
        )?
        .execute(params![
            key,
            task.project.as_str(),
            sealer.text_in("tasks.title", key, &title)?,
            sealer.text_in("tasks.notes", key, &notes)?,
            sealer.optional_in("tasks.object_id", key, task.object.as_ref().map(Id::as_str))?,
            task.state.word(),
            task.priority.word(),
            task.due.map(date_text),
            now(),
        ])?;
    found(n, "task")?;
    match turn {
        Some(Turn::Done) => {
            log(conn, &task.project, ActivityKind::TaskDone, &format!("{title}, done in the design"))
        }
        Some(Turn::Back) => log(conn, &task.project, ActivityKind::TaskBack, &title),
        None if newly_done => log(conn, &task.project, ActivityKind::TaskDone, &title),
        None => Ok(()),
    }
}

impl Library {
    fn unlocked(&self, project: &Id) -> Result<Sealer> {
        let sealer = self.sealer(project)?;
        if sealer.is_locked() { Err(Error::Locked) } else { Ok(sealer) }
    }

    /// A project's tasks, in the order set by `order_tasks`.
    pub fn tasks(&self, project: &Id) -> Result<Vec<Task>> {
        let sealer = self.unlocked(project)?;
        let sql = format!("SELECT {TASK} FROM tasks WHERE project_id = ?1 ORDER BY position, rowid");
        let mut all = self.conn.prepare_cached(&sql)?;
        let rows = all.query_map([project.as_str()], |r| read_task(r, &sealer))?;
        Ok(rows.filter_map(Result::transpose).collect::<Result<_, _>>()?)
    }

    /// The names of what a project's tasks are about, by the id in [`Task::object`], from
    /// the file as it was last read. Nothing for a protected project, nor for what is not
    /// in the design, or not yet.
    pub fn task_objects(&self, project: &Id) -> Result<HashMap<Id, String>> {
        let mut all = self.conn.prepare_cached(
            "SELECT object_id, name FROM search_items
             WHERE project_id = ?1 AND kind IN ('device', 'rack', 'subnet')
                 AND object_id IN (SELECT object_id FROM tasks WHERE project_id = ?1)",
        )?;
        let rows = all.query_map([project.as_str()], |r| Ok((id(r, 0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Unfinished tasks due on or before a day, in every project, soonest first.
    /// Those of locked projects and of projects in the trash are left out.
    pub fn due_tasks(&self, until: Date) -> Result<Vec<Task>> {
        let sql = format!(
            "SELECT {TASK} FROM tasks WHERE due <= ?1 AND state != 'done'
             AND project_id IN (SELECT id FROM projects WHERE trashed_at IS NULL) ORDER BY due, position"
        );
        let mut all = self.conn.prepare_cached(&sql)?;
        let mut rows = all.query([date_text(until)])?;
        let mut list = Vec::new();
        while let Some(r) = rows.next()? {
            list.extend(read_task(r, &self.sealer(&id(r, 1)?)?)?);
        }
        Ok(list)
    }

    /// Adds a task at the end of the list.
    pub fn add_task(&mut self, project: &Id, new: &NewTask) -> Result<Id> {
        let task = Id::new();
        self.add_task_as(&task, project, new)?;
        Ok(task)
    }

    /// Adds a task with an id it had before, so that whatever knew it still does.
    pub fn add_task_as(&mut self, task: &Id, project: &Id, new: &NewTask) -> Result<()> {
        let title = tidy_name(&without_secrets(&new.title).0).ok_or(Error::NameNeeded)?;
        let notes = watch::join(&without_secrets(&new.notes).0, new.watch.as_ref());
        check_notes(&notes)?;
        let sealer = self.unlocked(project)?;
        let key = task.as_str();
        let tx = self.write()?;
        let count: i64 =
            tx.query_row("SELECT count(*) FROM tasks WHERE project_id = ?1", [project.as_str()], |r| {
                r.get(0)
            })?;
        if count >= MAX_TASKS as i64 {
            return Err(Error::Limit { what: "The number of tasks", limit: MAX_TASKS.to_string() });
        }
        tx.execute(
            "INSERT INTO tasks (id, project_id, title, notes, object_id, state, priority, due, created_at,
                 done_at, position)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ifnull(max(position), 0) + 1
             FROM tasks WHERE project_id = ?2",
            params![
                key,
                project.as_str(),
                sealer.text_in("tasks.title", key, &title)?,
                sealer.text_in("tasks.notes", key, &notes)?,
                sealer.optional_in("tasks.object_id", key, new.object.as_ref().map(Id::as_str))?,
                new.state.word(),
                new.priority.word(),
                new.due.map(date_text),
                now(),
                (new.state == TaskState::Done).then(now),
            ],
        )?;
        log(&tx, project, ActivityKind::TaskAdded, &title)?;
        index_details(&tx, project)?;
        Ok(tx.commit()?)
    }

    /// Makes the change from one form of a task to another, and leaves whatever else has
    /// become of it since. The times are kept by the library.
    pub fn change_task(&mut self, before: &Task, after: &Task) -> Result<()> {
        let sealer = self.unlocked(&after.project)?;
        let tx = self.write()?;
        let mut task = one_task(&tx, &sealer, &after.project, &after.id)?.ok_or(Error::NotFound("task"))?;
        macro_rules! take {
            ($($field:ident)+) => {$(
                if before.$field != after.$field {
                    task.$field = after.$field.clone();
                }
            )+};
        }
        take!(title notes state priority due object watch);
        store_task(&tx, &sealer, &task, None)?;
        // Nothing else of it can be searched for.
        if before.title != after.title || before.notes != after.notes {
            index_details(&tx, &task.project)?;
        }
        Ok(tx.commit()?)
    }

    /// Brings watched tasks up to date with what was seen of what they are about. Each is
    /// read first, so what a person has just said about it counts. Returns those that were
    /// ticked or opened again.
    pub fn see_tasks(&mut self, project: &Id, seen: &[(Id, Sight)]) -> Result<Vec<(Task, Turn)>> {
        let sealer = self.unlocked(project)?;
        let tx = self.write()?;
        let mut turned = Vec::new();
        for (id, sight) in seen {
            let Some(task) = one_task(&tx, &sealer, project, id)? else { continue };
            let Some((task, turn)) = task.seen(*sight, now()) else { continue };
            store_task(&tx, &sealer, &task, turn)?;
            turned.extend(turn.map(|turn| (task, turn)));
        }
        Ok(tx.commit().map(|()| turned)?)
    }

    pub fn delete_task(&mut self, project: &Id, task: &Id) -> Result<()> {
        let tx = self.write()?;
        let n = tx.execute(
            "DELETE FROM tasks WHERE id = ?1 AND project_id = ?2",
            [task.as_str(), project.as_str()],
        )?;
        found(n, "task")?;
        index_details(&tx, project)?;
        Ok(tx.commit()?)
    }

    /// Puts a project's tasks in this order. Any left out follow, as they were.
    pub fn order_tasks(&mut self, project: &Id, order: &[Id]) -> Result<()> {
        let tx = self.write()?;
        tx.execute(
            "UPDATE tasks SET position = position + ?2 WHERE project_id = ?1",
            params![project.as_str(), order.len() as i64],
        )?;
        let first: i64 = tx.query_row(
            "SELECT ifnull(min(position), 0) FROM tasks WHERE project_id = ?1",
            [project.as_str()],
            |r| r.get(0),
        )?;
        for (i, task) in order.iter().enumerate() {
            tx.execute(
                "UPDATE tasks SET position = ?3 WHERE id = ?1 AND project_id = ?2",
                params![task.as_str(), project.as_str(), first - order.len() as i64 + i as i64],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// A project's milestones, soonest first and undated ones last.
    pub fn milestones(&self, project: &Id) -> Result<Vec<Milestone>> {
        let sealer = self.unlocked(project)?;
        let mut all = self.conn.prepare_cached(
            "SELECT id, title, due, done_at FROM milestones WHERE project_id = ?1
             ORDER BY due IS NULL, due, rowid",
        )?;
        let mut rows = all.query([project.as_str()])?;
        let mut list = Vec::new();
        while let Some(r) = rows.next()? {
            let milestone = id(r, 0)?;
            let title = sealer.text_out("milestones.title", milestone.as_str(), r.get(1)?);
            let (due, done_at) = (date(r, 2)?, r.get(3)?);
            list.extend(title.map(|title| Milestone {
                id: milestone,
                project: project.clone(),
                title,
                due,
                done_at,
            }));
        }
        Ok(list)
    }

    /// Milestones with a date that are not reached, in every project, soonest first. Those of
    /// locked projects and of projects in the trash are left out.
    pub fn open_milestones(&self) -> Result<Vec<Milestone>> {
        let mut all = self.conn.prepare_cached(
            "SELECT id, title, due, project_id FROM milestones WHERE due IS NOT NULL AND done_at IS NULL
             AND project_id IN (SELECT id FROM projects WHERE trashed_at IS NULL) ORDER BY due, rowid",
        )?;
        let mut rows = all.query([])?;
        let mut list = Vec::new();
        while let Some(r) = rows.next()? {
            let (milestone, project) = (id(r, 0)?, id(r, 3)?);
            let sealer = self.sealer(&project)?;
            if sealer.is_locked() {
                continue;
            }
            let title = sealer.text_out("milestones.title", milestone.as_str(), r.get(1)?);
            let due = date(r, 2)?;
            list.extend(title.map(|title| Milestone { id: milestone, project, title, due, done_at: None }));
        }
        Ok(list)
    }

    pub fn add_milestone(&mut self, project: &Id, title: &str, due: Option<Date>) -> Result<Id> {
        let milestone =
            Milestone { id: Id::new(), project: project.clone(), title: title.into(), due, done_at: None };
        self.put_milestone(&milestone, true)?;
        Ok(milestone.id)
    }

    /// Adds a milestone as it was before it was deleted.
    pub fn restore_milestone(&mut self, milestone: &Milestone) -> Result<()> {
        self.put_milestone(milestone, true)
    }

    /// Saves a changed milestone. Set `done_at` to mark it reached.
    pub fn update_milestone(&mut self, milestone: &Milestone) -> Result<()> {
        self.put_milestone(milestone, false)
    }

    fn put_milestone(&mut self, m: &Milestone, new: bool) -> Result<()> {
        let title = tidy_name(&without_secrets(&m.title).0).ok_or(Error::NameNeeded)?;
        let sealer = self.unlocked(&m.project)?;
        let (key, project) = (m.id.as_str(), m.project.as_str());
        let title = sealer.text_in("milestones.title", key, &title)?;
        let done: Option<Millis> = m.done_at;
        let sql = if new {
            "INSERT INTO milestones (id, project_id, title, due, done_at) VALUES (?1, ?2, ?3, ?4, ?5)"
        } else {
            "UPDATE milestones SET title = ?3, due = ?4, done_at = ?5 WHERE id = ?1 AND project_id = ?2"
        };
        entry(&self.conn, &m.project)?;
        found(self.conn.execute(sql, params![key, project, title, m.due.map(date_text), done])?, "milestone")
    }

    pub fn delete_milestone(&mut self, project: &Id, milestone: &Id) -> Result<()> {
        let n = self.conn.execute(
            "DELETE FROM milestones WHERE id = ?1 AND project_id = ?2",
            [milestone.as_str(), project.as_str()],
        )?;
        found(n, "milestone")
    }
}
