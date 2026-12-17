use crate::{catalog::Exercise, runner::Checks};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};

pub struct Store(Connection);

pub struct Session {
    pub id: i64,
    pub index: usize,
    pub draft: String,
    pub elapsed_ms: u64,
    pub hints: usize,
    pub revealed: bool,
    pub pasted: bool,
    pub solved: bool,
    pub attempts: usize,
    pub last_result: Option<Checks>,
}

impl Session {
    pub fn assisted(&self) -> bool {
        self.hints > 0 || self.revealed || self.pasted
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
    }

    pub fn summary(&self) -> String {
        format!(
            "Shown {}  Solved {}  Failed {}  First try {}/{}  Unaided first {}",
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
        Self::init(Connection::open(dir.join("progress.sqlite3"))?)
    }

    pub fn init(db: Connection) -> Result<Self> {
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
            COMMIT;",
        )?;
        Ok(Self(db))
    }

    pub fn resume(&mut self, items: &mut [Exercise]) -> Result<Session> {
        let active = self.0.query_row(
            "SELECT e.content FROM sessions s JOIN exercises e ON e.version=s.version WHERE s.active=1",
            [], |r| r.get::<_, String>(0)
        ).optional()?;
        if let Some(content) = active {
            let saved: Exercise = serde_json::from_str(&content)?;
            let index = items
                .iter()
                .position(|e| e.drill.id == saved.drill.id)
                .context("Saved exercise is missing from the catalog")?;
            items[index] = saved;
            self.current(index)
        } else {
            self.begin(&items[0], 0)
        }
    }

    pub fn begin(&mut self, item: &Exercise, index: usize) -> Result<Session> {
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
        tx.commit()?;
        self.current(index)
    }

    fn current(&self, index: usize) -> Result<Session> {
        let mut session = self.0.query_row(
            "SELECT id,draft,elapsed_ms,hints,revealed,pasted,solved,
             (SELECT count(*) FROM submissions WHERE session=s.id AND passed IS NOT NULL)
             FROM sessions s WHERE active=1",
            [],
            |r| {
                Ok(Session {
                    index,
                    id: r.get(0)?,
                    draft: r.get(1)?,
                    elapsed_ms: r.get(2)?,
                    hints: r.get(3)?,
                    revealed: r.get(4)?,
                    pasted: r.get(5)?,
                    solved: r.get(6)?,
                    attempts: r.get(7)?,
                    last_result: None,
                })
            },
        )?;
        let result: Option<String> = self.0.query_row(
            "SELECT results FROM submissions WHERE session=? AND passed IS NOT NULL ORDER BY id DESC LIMIT 1",
            [session.id], |r| r.get(0)).optional()?;
        session.last_result = result.map(|s| serde_json::from_str(&s)).transpose()?;
        Ok(session)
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

    pub fn submit(&self, s: &Session) -> Result<i64> {
        self.0.execute(
            "INSERT INTO submissions(session,code,assisted,elapsed_ms) VALUES (?,?,?,?)",
            params![s.id, s.draft, s.assisted(), s.elapsed_ms],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn finish(&mut self, s: &mut Session, submission: i64, checks: Checks) -> Result<()> {
        let passed = checks.iter().all(Option::is_none);
        let tx = self.0.transaction()?;
        let updated = tx.execute(
            "UPDATE submissions SET passed=?,results=?
             WHERE id=? AND session=? AND passed IS NULL",
            params![passed, serde_json::to_string(&checks)?, submission, s.id],
        )?;
        ensure!(updated == 1, "Submission already graded or not found");
        if passed {
            tx.execute("UPDATE sessions SET solved=1 WHERE id=?", [s.id])?;
        }
        tx.commit()?;
        s.solved = passed;
        s.attempts += 1;
        s.last_result = Some(checks);
        Ok(())
    }

    pub fn stats(&self, items: &[Exercise]) -> Result<Vec<Stats>> {
        let mut stats = vec![Stats::default(); items.len()];
        let mut stmt = self.0.prepare("
            SELECT e.slug, count(*), sum(s.solved), sum(
                (SELECT count(*) FROM submissions WHERE session=s.id AND passed=0)
            ), sum(first.passed), count(first.id), sum(first.passed AND NOT first.assisted), max(s.id)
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
        db.finish(&mut s, id, vec![Some("wrong".into())])?;
        assert!(db.finish(&mut s, id, vec![None]).is_err());
        drop(db);
        let mut db = open()?;
        let mut s = db.resume(&mut items)?;
        assert_eq!(s.draft, "unfinished code");
        assert!(s.assisted());
        assert_eq!(s.attempts, 1);
        let retry = db.submit(&s)?;
        db.finish(&mut s, retry, vec![None])?;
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
        db.finish(&mut next, id, vec![None])?;
        let b = db.stats(&items)?[1];
        assert_eq!((b.first_passes, b.unaided), (1, 0));
        Ok(())
    }
}
