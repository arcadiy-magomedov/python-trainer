use crate::learning::{Learning, Observation};
use crate::vocabulary::{Goal, Vocabulary};
use crate::{catalog::Exercise, runner::Checks};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};

pub struct Store(Connection);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Thread {
    Practice(i64),
    Submission(i64),
}

pub struct Submission {
    pub id: i64,
    pub code: String,
    pub checks: Checks,
}

pub struct Session {
    pub goal: Goal,
    pub used: Vec<String>,
    pub id: i64,
    pub index: usize,
    pub draft: String,
    pub elapsed_ms: u64,
    pub hints: usize,
    pub used_reference: bool,
    pub revealed: bool,
    pub pasted: bool,
    pub solved: bool,
    pub attempts: usize,
    pub last_result: Option<Checks>,
}

impl Session {
    pub fn assisted(&self) -> bool {
        self.hints > 0 || self.used_reference || self.revealed || self.pasted
    }
}

#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub shown: usize,
    pub solved: usize,
    pub failures: usize,
    pub first_passes: usize,
    pub graded: usize,
    pub unaided: usize,
    pub last_id: i64,
    pub hints: usize,
    pub reveals: usize,
    pub skipped: usize,
}

impl Stats {
    pub fn add(&mut self, other: &Self) {
        self.shown += other.shown;
        self.solved += other.solved;
        self.failures += other.failures;
        self.first_passes += other.first_passes;
        self.graded += other.graded;
        self.unaided += other.unaided;
        self.last_id = self.last_id.max(other.last_id);
        self.hints += other.hints;
        self.reveals += other.reveals;
        self.skipped += other.skipped;
    }

    pub fn summary(&self) -> String {
        format!(
            "Shown {}  Solved {}  Failed attempts {}  First try {}/{}  Unaided first passes {}",
            self.shown, self.solved, self.failures, self.first_passes, self.graded, self.unaided
        )
    }
}

impl Store {
    pub fn open() -> Result<Self> {
        let dir = dirs::data_local_dir()
            .context("No local app data directory")?
            .join("pytrain");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("progress.sqlite3");
        let db = Connection::open(&path)?;
        if db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? == 0
            && path.metadata()?.len() > 0
        {
            let backup = dir.join("progress-before-v1.sqlite3");
            if !backup.exists() {
                db.execute("VACUUM INTO ?1", [backup.to_string_lossy()])?;
            }
        }
        Self::init(db)
    }

    pub fn init(db: Connection) -> Result<Self> {
        ensure!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? <= 1,
            "Progress database was created by a newer trainer"
        );
        db.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            BEGIN;
            CREATE TABLE IF NOT EXISTS exercises (
                version INTEGER PRIMARY KEY, slug TEXT NOT NULL, content TEXT UNIQUE NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sessions (
                id INTEGER PRIMARY KEY, version INTEGER NOT NULL REFERENCES exercises,
                opened INTEGER DEFAULT (unixepoch()), active INTEGER UNIQUE,
                draft TEXT NOT NULL, elapsed_ms INTEGER DEFAULT 0,
                hints INTEGER DEFAULT 0, revealed INTEGER DEFAULT 0, pasted INTEGER DEFAULT 0,
                solved INTEGER DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS submissions (
                id INTEGER PRIMARY KEY, session INTEGER NOT NULL REFERENCES sessions,
                created INTEGER DEFAULT (unixepoch()), code TEXT NOT NULL,
                assisted INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL, results TEXT, passed INTEGER
            );
            CREATE INDEX IF NOT EXISTS by_session ON submissions(session, id);
            CREATE TABLE IF NOT EXISTS coaching (
                submission INTEGER PRIMARY KEY REFERENCES submissions, advice TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS practice_chat (
                session INTEGER PRIMARY KEY REFERENCES sessions, transcript TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS variants (
                slug TEXT PRIMARY KEY, content TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY,value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS reference_use (
                session INTEGER PRIMARY KEY REFERENCES sessions
            );
            CREATE TABLE IF NOT EXISTS api_goals (
                session INTEGER PRIMARY KEY REFERENCES sessions, goal TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS api_usage (
                submission INTEGER PRIMARY KEY REFERENCES submissions, calls TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS pending (
                session INTEGER PRIMARY KEY REFERENCES sessions, submission INTEGER REFERENCES submissions
            );
            PRAGMA user_version = 1;
            COMMIT;",
        )?;
        Ok(Self(db))
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row("SELECT value FROM settings WHERE key=?", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0
            .execute("INSERT OR REPLACE INTO settings VALUES (?,?)", [key, value])?;
        Ok(())
    }

    pub fn remember(&self, item: &Exercise) -> Result<()> {
        self.0.execute(
            "INSERT INTO variants VALUES (?,?)",
            params![item.drill.id, serde_json::to_string(item)?],
        )?;
        Ok(())
    }

    pub fn variants(&self) -> Result<Vec<Exercise>> {
        let mut stmt = self
            .0
            .prepare("SELECT content FROM variants ORDER BY rowid")?;
        stmt.query_map([], |row| row.get::<_, String>(0))?
            .map(|s| Ok(serde_json::from_str(&s?)?))
            .collect()
    }

    pub fn learning(&self) -> Result<Learning> {
        let mut stmt = self.0.prepare(
            "SELECT e.content,s.id,coalesce(first.created,s.opened),first.passed,first.assisted,
            CASE WHEN s.solved THEN s.elapsed_ms END
            FROM sessions s JOIN exercises e ON s.version=e.version
            LEFT JOIN submissions first ON first.id=(
                SELECT min(id) FROM submissions WHERE session=s.id AND passed IS NOT NULL
            ) ORDER BY s.id",
        )?;
        let mut state = Learning::with_vocabulary(self.vocabulary()?);
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let e: Exercise = serde_json::from_str(&row.get::<_, String>(0)?)?;
            state.record(
                &e,
                Observation {
                    id: row.get(1)?,
                    at: row.get(2)?,
                    passed: row.get(3)?,
                    independent: row.get::<_, Option<bool>>(4)? == Some(false),
                    solve_ms: row.get(5)?,
                },
            );
        }
        Ok(state)
    }

    fn vocabulary(&self) -> Result<Vocabulary> {
        let mut vocabulary = Vocabulary::default();
        let mut stmt=self.0.prepare(
            "WITH problems AS (
                SELECT version,substr(slug,1,instr(slug || ':', ':')-1) AS root FROM exercises
             ), first_seen AS (
                SELECT e.root, min(s.id) AS first_id FROM sessions s
                JOIN problems e ON e.version=s.version GROUP BY e.root
             )
             SELECT s.id,g.goal,u.calls,a.passed,
             e.slug=p.root AND s.id=f.first_id AND NOT a.assisted AND a.id=(SELECT min(id) FROM submissions WHERE session=s.id AND passed IS NOT NULL)
             FROM api_usage u JOIN submissions a ON a.id=u.submission
             JOIN sessions s ON s.id=a.session JOIN exercises e ON e.version=s.version
             JOIN problems p ON p.version=s.version JOIN first_seen f ON f.root=p.root
             LEFT JOIN api_goals g ON g.session=s.id ORDER BY a.id")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let goal: Goal = r
                .get::<_, Option<String>>(1)?
                .map(|v| serde_json::from_str(&v))
                .transpose()?
                .unwrap_or_default();
            let used: Vec<String> = serde_json::from_str(&r.get::<_, String>(2)?)?;
            vocabulary.record(r.get(0)?, &goal, &used, r.get(3)?, r.get(4)?);
        }
        Ok(vocabulary)
    }

    pub fn last_submission(&self, session: i64) -> Result<Option<Submission>> {
        let row = self.0.query_row(
            "SELECT id,code,results FROM submissions WHERE session=? AND passed IS NOT NULL ORDER BY id DESC LIMIT 1",
            [session], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_,String>(2)?))
        ).optional()?;
        row.map(|(id, code, results)| {
            Ok(Submission {
                id,
                code,
                checks: serde_json::from_str(&results)?,
            })
        })
        .transpose()
    }

    pub fn transcript(&self, thread: Thread) -> Result<String> {
        let (query, id) = match thread {
            Thread::Practice(id) => ("SELECT transcript FROM practice_chat WHERE session=?", id),
            Thread::Submission(id) => ("SELECT advice FROM coaching WHERE submission=?", id),
        };
        Ok(self
            .0
            .query_row(query, [id], |row| row.get(0))
            .optional()?
            .unwrap_or_default())
    }

    pub fn append_turn(&self, thread: Thread, text: &str) -> Result<()> {
        let (query,id)=match thread {
            Thread::Practice(id)=>("INSERT INTO practice_chat VALUES (?,?)
                ON CONFLICT(session) DO UPDATE SET transcript=practice_chat.transcript || char(10,10) || excluded.transcript",id),
            Thread::Submission(id)=>("INSERT INTO coaching VALUES (?,?)
                ON CONFLICT(submission) DO UPDATE SET advice=coaching.advice || char(10,10) || excluded.advice",id),
        };
        self.0.execute(query, params![id, text])?;
        Ok(())
    }

    pub fn history(&self, offset: usize) -> Result<Option<String>> {
        Ok(self.0.query_row("SELECT json_extract(e.content,'$.drill.title'), datetime(a.created,'unixepoch','localtime'),
        a.code,a.passed,a.assisted,a.elapsed_ms,a.results,c.advice,s.hints,s.revealed,u.calls
            FROM submissions a JOIN sessions s ON a.session=s.id JOIN exercises e ON e.version=s.version
            LEFT JOIN coaching c ON c.submission=a.id LEFT JOIN api_usage u ON u.submission=a.id
            WHERE a.passed IS NOT NULL ORDER BY a.id DESC LIMIT 1 OFFSET ?",
            [offset],|row|{
                let (title,date,code)=(row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?);
                let status=if row.get::<_,bool>(3)?{"Passed"}else{"Failed"};
                let help=if row.get::<_,bool>(4)?{"assisted"}else{"unaided"};
                let seconds=row.get::<_,u64>(5)?/1000;
                let errors=row.get::<_,String>(6)?;
                let advice=row.get::<_,Option<String>>(7)?.unwrap_or_default();
                let hints=row.get::<_,u64>(8)?;
                let revealed=row.get::<_,bool>(9)?;
                let calls=row.get::<_,Option<String>>(10)?.map(|s|format!("\nObserved APIs: {s}")).unwrap_or_default();
                Ok(format!("{title} | {date}\n{status} | {help} | {seconds}s | drill hints {hints} | revealed {revealed}{calls}\n\n{code}\n\n{errors}\n\n{advice}"))
            }).optional()?)
    }

    pub fn pending(&self, session: i64) -> Result<Option<(i64, String)>> {
        Ok(self.0.query_row("SELECT a.id,a.code FROM pending p JOIN submissions a ON a.id=p.submission WHERE p.session=?",
            [session],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
    }

    pub fn cancel(&self, session: i64) -> Result<()> {
        self.0
            .execute("DELETE FROM pending WHERE session=?", [session])?;
        Ok(())
    }

    pub fn resume(&mut self, items: &mut Vec<Exercise>) -> Result<Session> {
        let active = self.0.query_row(
            "SELECT e.content FROM sessions s JOIN exercises e ON e.version=s.version WHERE s.active=1",
            [], |r| r.get::<_, String>(0)
        ).optional()?;
        if let Some(content) = active {
            let saved: Exercise = serde_json::from_str(&content)?;
            let index = items
                .iter()
                .position(|e| e.drill.id == saved.drill.id)
                .unwrap_or(items.len());
            if index == items.len() {
                items.push(saved);
            } else if !items[index].drill.same_contract(&saved.drill) {
                // Use corrected instructions on resume only when the grading contract is unchanged.
                items[index] = saved;
            }
            self.current(index)
        } else {
            self.begin(&items[0], 0)
        }
    }

    pub fn begin(&mut self, item: &Exercise, index: usize) -> Result<Session> {
        self.begin_goal(item, index, &Goal::default())
    }

    pub fn begin_goal(&mut self, item: &Exercise, index: usize, goal: &Goal) -> Result<Session> {
        let tx = self.0.transaction()?;
        let content = serde_json::to_string(item)?;
        tx.execute(
            "INSERT INTO exercises(slug,content) VALUES (?,?) ON CONFLICT(content) DO NOTHING",
            params![item.drill.id, content],
        )?;
        tx.execute("UPDATE sessions SET active=NULL WHERE active=1", [])?;
        tx.execute(
            "INSERT INTO sessions(version,active,draft)
            SELECT version,1,? FROM exercises WHERE content=?",
            params![item.starter(), content],
        )?;
        let session_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO api_goals(session,goal) VALUES (?,?)",
            params![session_id, serde_json::to_string(goal)?],
        )?;
        tx.commit()?;
        self.current(index)
    }

    pub fn goal(&self, session: i64) -> Result<Goal> {
        let raw = self
            .0
            .query_row(
                "SELECT goal FROM api_goals WHERE session=?",
                [session],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(raw
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default())
    }

    fn current(&self, index: usize) -> Result<Session> {
        let mut session = self.0.query_row(
            "SELECT id,draft,elapsed_ms,hints,revealed,pasted,solved,
             (SELECT count(*) FROM submissions WHERE session=s.id AND passed IS NOT NULL),
             EXISTS(SELECT 1 FROM reference_use WHERE session=s.id)
             FROM sessions s WHERE active=1",
            [],
            |r| {
                Ok(Session {
                    goal: Goal::default(),
                    used: Vec::new(),
                    index,
                    id: r.get(0)?,
                    draft: r.get(1)?,
                    elapsed_ms: r.get(2)?,
                    hints: r.get(3)?,
                    revealed: r.get(4)?,
                    pasted: r.get(5)?,
                    solved: r.get(6)?,
                    attempts: r.get(7)?,
                    used_reference: r.get(8)?,
                    last_result: None,
                })
            },
        )?;
        let result: Option<String> = self.0.query_row(
            "SELECT results FROM submissions WHERE session=? AND passed IS NOT NULL ORDER BY id DESC LIMIT 1",
            [session.id], |r| r.get(0)).optional()?;
        session.last_result = result.map(|s| serde_json::from_str(&s)).transpose()?;
        session.goal = self.goal(session.id)?;
        if let Some(used)=self.0.query_row("SELECT u.calls FROM submissions a JOIN api_usage u ON u.submission=a.id WHERE a.session=? ORDER BY a.id DESC LIMIT 1",
            [session.id],|r|r.get::<_,String>(0)).optional()? {
            session.used=serde_json::from_str(&used)?;
        }
        Ok(session)
    }

    pub fn use_reference(&self, s: &mut Session) -> Result<()> {
        if !s.solved && !s.used_reference {
            self.0.execute(
                "INSERT INTO reference_use(session) VALUES (?) ON CONFLICT DO NOTHING",
                [s.id],
            )?;
            s.used_reference = true;
        }
        Ok(())
    }

    pub fn save(&self, s: &Session) -> Result<()> {
        let updated = self.0.execute(
            "UPDATE sessions SET draft=?,elapsed_ms=?,hints=?,revealed=?,pasted=?
             WHERE id=? AND active=1",
            params![s.draft, s.elapsed_ms, s.hints, s.revealed, s.pasted, s.id],
        )?;
        ensure!(updated == 1, "Another session changed the active drill");
        Ok(())
    }

    pub fn submit(&mut self, s: &Session) -> Result<i64> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO submissions(session,code,assisted,elapsed_ms) VALUES (?,?,?,?)",
            params![s.id, s.draft, s.assisted(), s.elapsed_ms],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO pending VALUES (?,?)", params![s.id, id])?;
        tx.commit()?;
        Ok(id)
    }

    pub fn finish(
        &mut self,
        s: &mut Session,
        submission: i64,
        checks: Checks,
        used: Vec<String>,
    ) -> Result<()> {
        let passed = checks.iter().all(Option::is_none);
        let tx = self.0.transaction()?;
        let updated = tx.execute(
            "UPDATE submissions SET passed=?,results=?
             WHERE id=? AND session=? AND passed IS NULL",
            params![passed, serde_json::to_string(&checks)?, submission, s.id],
        )?;
        ensure!(updated == 1, "Submission already graded or not found");
        tx.execute(
            "INSERT INTO api_usage(submission,calls) VALUES (?,?)",
            params![submission, serde_json::to_string(&used)?],
        )?;
        tx.execute("DELETE FROM pending WHERE submission=?", [submission])?;
        if passed {
            tx.execute("UPDATE sessions SET solved=1 WHERE id=?", [s.id])?;
        }
        tx.commit()?;
        s.solved = passed;
        s.used = used;
        s.attempts += 1;
        s.last_result = Some(checks);
        Ok(())
    }

    pub fn stats(&self, items: &[Exercise]) -> Result<Vec<Stats>> {
        let mut stats = vec![Stats::default(); items.len()];
        let mut stmt = self.0.prepare("
            SELECT e.slug, count(*), sum(s.solved), sum(
                (SELECT count(*) FROM submissions WHERE session=s.id AND passed=0)
            ), sum(first.passed), count(first.id), sum(first.passed AND NOT first.assisted), max(s.id),
            sum(s.hints),sum(s.revealed),sum(s.active IS NULL AND NOT s.solved)
            FROM sessions s JOIN exercises e ON s.version=e.version
            LEFT JOIN submissions first ON first.id=(
                SELECT min(id) FROM submissions WHERE session=s.id AND passed IS NOT NULL
            ) GROUP BY e.slug")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let slug: String = r.get(0)?;
            if let Some(i) = items.iter().position(|item| item.drill.id == slug) {
                stats[i] = Stats {
                    shown: r.get(1)?,
                    solved: r.get(2)?,
                    failures: r.get(3)?,
                    first_passes: r.get::<_, Option<usize>>(4)?.unwrap_or_default(),
                    graded: r.get(5)?,
                    unaided: r.get::<_, Option<usize>>(6)?.unwrap_or_default(),
                    last_id: r.get(7)?,
                    hints: r.get(8)?,
                    reveals: r.get(9)?,
                    skipped: r.get(10)?,
                };
            }
        }
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    #[test]
    fn resume_updates_instructions_without_changing_saved_checks_or_draft() -> Result<()> {
        let mut db = Store::init(Connection::open_in_memory()?)?;
        let mut items = catalog::load()?;
        let index = items
            .iter()
            .position(|e| e.drill.id == "log-errors:size")
            .unwrap();
        let mut old = items[index].clone();
        old.drill.prompt = "Old description".into();
        let mut session = db.begin(&old, index)?;
        session.draft = "work in progress".into();
        db.save(&session)?;
        let updated = items[index].drill.prompt.clone();
        assert_eq!(db.resume(&mut items)?.draft, session.draft);
        assert_eq!(items[index].drill.prompt, updated);
        items[index].drill.cases.pop();
        db.resume(&mut items)?;
        assert_eq!(items[index].drill.cases, old.drill.cases);
        assert_eq!(items[index].drill.prompt, old.drill.prompt);
        Ok(())
    }

    #[test]
    fn migration_failure_leaves_original_database_intact() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("migration.db");
        let db = Connection::open(&file)?;
        db.execute_batch(
            "CREATE TABLE submissions(legacy TEXT); INSERT INTO submissions VALUES ('unchanged');",
        )?;
        assert!(Store::init(db).is_err());
        let db = Connection::open(&file)?;
        assert_eq!(
            db.query_row("SELECT legacy FROM submissions", [], |r| r
                .get::<_, String>(0))?,
            "unchanged"
        );
        assert!(!db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='sessions')",
            [],
            |row| row.get::<_, bool>(0)
        )?);
        Ok(())
    }

    #[test]
    fn failed_save_does_not_replace_draft() -> Result<()> {
        let mut db = Store::init(Connection::open_in_memory()?)?;
        let mut items = catalog::load()?;
        let mut s = db.resume(&mut items)?;
        let draft = s.draft.clone();
        db.0.pragma_update(None, "query_only", true)?;
        s.draft = "new draft".into();
        assert!(db.save(&s).is_err());
        assert_eq!(db.resume(&mut items)?.draft, draft);
        db.0.pragma_update(None, "query_only", false)?;
        db.save(&s)?;
        assert_eq!(db.resume(&mut items)?.draft, "new draft");
        Ok(())
    }

    #[test]
    fn restart_and_retry_preserve_first_submission_and_assistance() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let open = || Store::init(Connection::open(dir.path().join("test.db"))?);
        let mut items = catalog::load()?;
        let mut db = open()?;
        let mut s = db.resume(&mut items)?;
        s.draft = "unfinished code".into();
        s.revealed = true;
        db.save(&s)?;
        let id = db.submit(&s)?;
        db.finish(&mut s, id, vec![Some("wrong".into())], vec![])?;
        assert!(db.finish(&mut s, id, vec![None], vec![]).is_err());
        drop(db);
        let mut db = open()?;
        let mut s = db.resume(&mut items)?;
        assert_eq!(s.draft, "unfinished code");
        assert!(s.assisted());
        assert_eq!(s.attempts, 1);
        let retry = db.submit(&s)?;
        db.finish(&mut s, retry, vec![None], vec![])?;
        assert!(db.resume(&mut items)?.solved);
        let a = db.stats(&items)?[0];
        assert_eq!(
            (a.shown, a.solved, a.failures, a.first_passes, a.graded),
            (1, 1, 1, 0, 1)
        );
        let mut next = db.begin(&items[1], 1)?;
        next.hints = 1;
        db.save(&next)?;
        let id = db.submit(&next)?;
        db.finish(&mut next, id, vec![None], vec![])?;
        let b = db.stats(&items)?[1];
        assert_eq!((b.first_passes, b.unaided), (1, 0));
        Ok(())
    }
}
