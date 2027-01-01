use crate::model::Result;
use crate::model::db::db_schema::recreate_db;
use modql::SqliteFromRow;
use rusqlite::types::FromSql;
use rusqlite::{Connection, OptionalExtension, Params};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct Db {
	con: Arc<Mutex<Connection>>,
}

pub struct DbTx<'a> {
	tx: &'a rusqlite::Transaction<'a>,
}

/// Constructor & Setup
impl Db {
	pub fn new() -> Result<Self> {
		// let con = Connection::open(".mock-db.sqlite")?;
		let con = Connection::open_in_memory()?;
		con.pragma_update(None, "foreign_keys", true)?;
		recreate_db(&con)?;
		let con = Arc::new(Mutex::new(con));

		Ok(Self { con })
	}

	pub async fn recreate(&self) -> Result<()> {
		let con = self.con.lock()?;
		recreate_db(&con)?;
		Ok(())
	}

	pub async fn exec_in_tx<R, F>(&self, f: F) -> Result<R>
	where
		F: FnOnce(&DbTx) -> Result<R>,
	{
		self.exec_in_tx_sync(f)
	}

	pub(in crate::model) async fn exec_in_blocking_tx<R, F>(&self, f: F) -> Result<R>
	where
		R: Send + 'static,
		F: FnOnce(&DbTx) -> Result<R> + Send + 'static,
	{
		let db = self.clone();
		tokio::task::spawn_blocking(move || db.exec_in_tx_sync(f))
			.await
			.map_err(crate::model::Error::custom_from_err)?
	}

	pub(in crate::model) fn exec_in_tx_sync<R, F>(&self, f: F) -> Result<R>
	where
		F: FnOnce(&DbTx) -> Result<R>,
	{
		let mut conn_g = self.con.lock()?;
		let tx = conn_g.transaction()?;
		let tx_db = DbTx { tx: &tx };

		// exec the function
		let res = f(&tx_db);

		if res.is_ok() {
			tx.commit()?;
		} else {
			tx.rollback()?;
		}

		res
	}
}

// Executors
impl Db {
	/// Execute a parameterized sql with its params, and return the number of rows affected
	/// returns: number of rows affected
	pub async fn exec(&self, sql: &str, params: impl Params) -> Result<usize> {
		let conn_g = self.con.lock()?;
		_exec(&conn_g, sql, params)
	}

	/// Perform a sql exec and return the first row and first value as num
	/// NOTE: This is useful for query with RETURNING ID
	/// e.g., `db.exec_as_num("select count(*) from person", [] )`
	pub async fn exec_returning_num(&self, sql: &str, params: impl Params) -> Result<i64> {
		let conn_g = self.con.lock()?;
		_exec_returning_num(&conn_g, sql, params)
	}

	/// Perform a sql exec and returns the first value of the first row and
	/// cast it to the type T
	/// ```
	/// # async fn doc() -> Result<(), Box<dyn std::error::Error>> {
	/// # use zc_base::Db;
	/// let db = Db::new()?;
	/// db.exec("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)", []).await?;
	/// db.exec("INSERT INTO t (id, name) VALUES (42, 'foo')", []).await?;
	/// let id: i64 = db.exec_returning_as("SELECT id FROM t WHERE name = ?1", ["foo"]).await?;
	/// assert_eq!(id, 42);
	/// # Ok(())
	/// # }
	/// ```
	pub async fn exec_returning_as<T: FromSql>(&self, sql: &str, params: impl Params) -> Result<T> {
		let conn_g = self.con.lock()?;
		_exec_returning_as(&conn_g, sql, params)
	}

	pub async fn exec_returning_as_optional<T: FromSql>(&self, sql: &str, params: impl Params) -> Result<Option<T>> {
		let conn_g = self.con.lock()?;
		_exec_returning_as_optional(&conn_g, sql, params)
	}

	/// Fetch the first row and cast to to Option<T>
	/// NOTE: This assume the sql would have the LIMIT 1 added
	/// TODO: Might want to add the LIMIT 1 if not already (not sure)
	pub async fn fetch_first<P, T>(&self, sql: &str, params: P) -> Result<Option<T>>
	where
		P: Params,
		T: SqliteFromRow,
	{
		let conn_g = self.con.lock()?;
		_fetch_first::<P, T>(&conn_g, sql, params)
	}

	pub(in crate::model) async fn fetch_first_in_blocking<P, T>(
		&self,
		sql: &'static str,
		params: P,
	) -> Result<Option<T>>
	where
		P: Params + Send + 'static,
		T: SqliteFromRow + Send + 'static,
	{
		let db = self.clone();
		tokio::task::spawn_blocking(move || {
			let conn_g = db.con.lock()?;
			_fetch_first::<P, T>(&conn_g, sql, params)
		})
		.await
		.map_err(crate::model::Error::custom_from_err)?
	}

	pub async fn fetch_all<P, T>(&self, sql: &str, params: P) -> Result<Vec<T>>
	where
		P: Params,
		T: SqliteFromRow,
	{
		let conn_g = self.con.lock()?;
		_fetch_all::<P, T>(&conn_g, sql, params)
	}

	pub(in crate::model) async fn fetch_all_in_blocking<P, T>(&self, sql: &'static str, params: P) -> Result<Vec<T>>
	where
		P: Params + Send + 'static,
		T: SqliteFromRow + Send + 'static,
	{
		let db = self.clone();
		tokio::task::spawn_blocking(move || {
			let conn_g = db.con.lock()?;
			_fetch_all::<P, T>(&conn_g, sql, params)
		})
		.await
		.map_err(crate::model::Error::custom_from_err)?
	}
}

impl<'a> DbTx<'a> {
	pub fn exec(&self, sql: &str, params: impl Params) -> Result<usize> {
		_exec(self.tx, sql, params)
	}

	pub fn exec_returning_num(&self, sql: &str, params: impl Params) -> Result<i64> {
		_exec_returning_num(self.tx, sql, params)
	}

	pub fn exec_returning_as<T: FromSql>(&self, sql: &str, params: impl Params) -> Result<T> {
		_exec_returning_as(self.tx, sql, params)
	}

	pub fn exec_returning_as_optional<T: FromSql>(&self, sql: &str, params: impl Params) -> Result<Option<T>> {
		_exec_returning_as_optional(self.tx, sql, params)
	}

	pub fn fetch_first<P, T>(&self, sql: &str, params: P) -> Result<Option<T>>
	where
		P: Params,
		T: SqliteFromRow,
	{
		_fetch_first::<P, T>(self.tx, sql, params)
	}

	pub fn fetch_all<P, T>(&self, sql: &str, params: P) -> Result<Vec<T>>
	where
		P: Params,
		T: SqliteFromRow,
	{
		_fetch_all::<P, T>(self.tx, sql, params)
	}
}

// region:    --- Support

fn _exec(conn: &Connection, sql: &str, params: impl Params) -> Result<usize> {
	let row_affected = conn.execute(sql, params)?;
	Ok(row_affected)
}

fn _exec_returning_num(conn: &Connection, sql: &str, params: impl Params) -> Result<i64> {
	let mut stmt = conn.prepare(sql)?;
	let id = stmt.query_row(params, |r| r.get::<_, i64>(0))?;
	Ok(id)
}

fn _exec_returning_as<T: FromSql>(conn: &Connection, sql: &str, params: impl Params) -> Result<T> {
	let mut stmt = conn.prepare(sql)?;
	let res = stmt.query_row(params, |r| r.get::<_, T>(0))?;
	Ok(res)
}

fn _exec_returning_as_optional<T: FromSql>(conn: &Connection, sql: &str, params: impl Params) -> Result<Option<T>> {
	let mut stmt = conn.prepare(sql)?;
	let res = stmt.query_row(params, |r| r.get::<_, T>(0)).optional()?;
	Ok(res)
}

fn _fetch_first<P, T>(conn: &Connection, sql: &str, params: P) -> Result<Option<T>>
where
	P: Params,
	T: SqliteFromRow,
{
	let all: Vec<T> = _fetch_all(conn, sql, params)?;
	Ok(all.into_iter().next())
}

fn _fetch_all<P, T>(conn: &Connection, sql: &str, params: P) -> Result<Vec<T>>
where
	P: Params,
	T: SqliteFromRow,
{
	let mut stmt = conn.prepare(sql)?;
	let iter = stmt.query_and_then(params, |r| T::sqlite_from_row(r))?;
	let mut res = Vec::new();
	for item in iter {
		res.push(item?)
	}
	Ok(res)
}

// endregion: --- Support
