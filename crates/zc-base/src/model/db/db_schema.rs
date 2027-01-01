use crate::model::Result;
use rusqlite::Connection;

// Some notes:
// - Currently, the database is in-memory only, but it may become persistent at the session level.
// - All tables have an `id` used for same-db joins, and a `uid` which is a UUID blob,
//   intended for sharing outside of Rust or across databases.
// - `id` uses `AUTOINCREMENT` to ensure IDs are not reused if a row is deleted.
// - `MAIN_TABLES` are the main database tables for all metadata. They are designed to be relatively small and to scale well.
// - `CONTENT_TABLES` are designed to hold larger content and may have different trimming/cleaning strategies.
//    - A future strategy could involve having a set of content tables per run, using the b58 run.uid suffix. This would make it very fast to clean up old ones.
// - References between these two sets of tables are by `uid`, as they may eventually reside in different databases.

pub fn recreate_db(con: &Connection) -> Result<()> {
	create_schema(con)?;
	Ok(())
}

// region:    --- Main Tables

const RUN_TABLE: (&str, &str) = (
	"run",
	"
CREATE TABLE IF NOT EXISTS run (
		id          BLOB PRIMARY KEY,

		-- timestamps
		ctime       INTEGER NOT NULL,
		mtime       INTEGER NOT NULL,

		-- FKs
		space_id    BLOB NOT NULL,
		bench_id    BLOB NOT NULL,

		-- Request
		model       TEXT,
		prompt_uc_id BLOB REFERENCES ucontent(id),
		answer_uc_id BLOB REFERENCES ucontent(id),

		-- Response
		error_uc_id  BLOB REFERENCES ucontent(id),
		end         INTEGER,
		end_state   TEXT,
		total_cost  REAL,

		-- AIXC table
		aixc_idx_seq INTEGER NOT NULL DEFAULT 0,

		FOREIGN KEY (space_id, bench_id) REFERENCES bench(space_id, id)
) STRICT, WITHOUT ROWID",
);

const AIXC_TABLE: (&str, &str) = (
	"aixc",
	"
CREATE TABLE IF NOT EXISTS aixc (
		id                BLOB PRIMARY KEY,

		-- timestamps
		ctime             INTEGER NOT NULL,
		mtime             INTEGER NOT NULL,

		-- FKs
		run_id            BLOB NOT NULL REFERENCES run(id) ON DELETE CASCADE,
		space_id          BLOB,

		-- Metadata
		idx               INTEGER NOT NULL,
		label             TEXT,

		-- Execution times
		start             INTEGER,
		ai_start          INTEGER,
		ai_end            INTEGER,
		end               INTEGER,

		-- Model
		model_ov          TEXT,
		model_upstream    TEXT,

		-- Prompt
		prompt_uc_id      BLOB REFERENCES ucontent(id),

		-- Response States
		answer_uc_id      BLOB REFERENCES ucontent(id),
		error_uc_id       BLOB REFERENCES ucontent(id),
		end_state         TEXT,

		-- Usage
		usage_uc_id       BLOB REFERENCES ucontent(id),
		token_in          INTEGER,
		token_out         INTEGER,
		token_reason      INTEGER,
		token_cache_hit   INTEGER,
		token_cache_write INTEGER,
		cost              REAL
) STRICT, WITHOUT ROWID",
);

const SPACE_TABLE: (&str, &str) = (
	"space",
	"
CREATE TABLE IF NOT EXISTS space (
		id     BLOB PRIMARY KEY,

		-- timestamps
		ctime  INTEGER NOT NULL,
		mtime  INTEGER NOT NULL,

		-- Data
		dir    TEXT NOT NULL UNIQUE,
		label  TEXT
) STRICT, WITHOUT ROWID",
);

const UCONTENT_TABLE: (&str, &str) = (
	"ucontent",
	"
CREATE TABLE IF NOT EXISTS ucontent (
		id      BLOB PRIMARY KEY,

		-- timestamps
		ctime   INTEGER NOT NULL,
		mtime   INTEGER NOT NULL,

		-- Content
		hash    BLOB NOT NULL,
		is_json INTEGER NOT NULL DEFAULT 0,
		content TEXT
) STRICT, WITHOUT ROWID",
);

const BENCH_TABLE: (&str, &str) = (
	"bench",
	"
CREATE TABLE IF NOT EXISTS bench (
		id       BLOB PRIMARY KEY CHECK (length(id) = 16),
		space_id BLOB NOT NULL REFERENCES space(id),
		ctime    INTEGER NOT NULL,
		mtime    INTEGER NOT NULL,
		ltime    INTEGER NOT NULL CHECK (ltime >= mtime),
		name     TEXT NOT NULL,
		position INTEGER,
		archived INTEGER CHECK (archived IN (0, 1)),
		UNIQUE (space_id, id),

		CHECK (
			(name = 'default' AND position IS -1 AND coalesce(archived, 0) = 0)
			OR (name <> 'default' AND position IS NOT -1)
		)
) STRICT, WITHOUT ROWID",
);

const AGENT_TABLE: (&str, &str) = (
	"agent",
	"
CREATE TABLE IF NOT EXISTS agent (
		id                BLOB PRIMARY KEY CHECK (length(id) = 16),
		space_id          BLOB REFERENCES space(id),
		ctime             INTEGER NOT NULL,
		mtime             INTEGER NOT NULL,
		name              TEXT NOT NULL,
		main_tmpl         TEXT,
		main_tmpl_hash_b3 BLOB CHECK (length(main_tmpl_hash_b3) = 32)
) STRICT, WITHOUT ROWID",
);

const ALL_MAIN_TABLES: &[(&str, &str)] =
	&[UCONTENT_TABLE, RUN_TABLE, AIXC_TABLE, SPACE_TABLE, BENCH_TABLE, AGENT_TABLE];

// endregion: --- Main Tables

// region:    --- Support

fn create_schema(con: &Connection) -> Result<()> {
	for tables in [ALL_MAIN_TABLES] {
		for (_name, table_sql) in tables {
			con.execute(table_sql, ())?;
		}
	}

	con.execute("CREATE INDEX IF NOT EXISTS idx_ucontent_hash ON ucontent (hash)", ())?;
	con.execute(
		"CREATE INDEX IF NOT EXISTS run_bench_latest ON run (space_id, bench_id, ctime DESC, id DESC)",
		(),
	)?;
	con.execute("CREATE INDEX IF NOT EXISTS aixc_run_id ON aixc (run_id)", ())?;
	con.execute(
		"CREATE UNIQUE INDEX IF NOT EXISTS bench_default_space_id ON bench (space_id) WHERE position = -1",
		(),
	)?;
	con.execute(
		"CREATE UNIQUE INDEX IF NOT EXISTS agent_global_name ON agent (name) WHERE space_id IS NULL",
		(),
	)?;
	con.execute(
		"CREATE UNIQUE INDEX IF NOT EXISTS agent_space_name ON agent (space_id, name) WHERE space_id IS NOT NULL",
		(),
	)?;

	Ok(())
}

// endregion: --- Support
