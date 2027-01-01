//! The SQL both backends speak: arguments and rows as [`Value`]s, statements written once with `?N`
//! placeholders (Postgres is sent `$N`), and a connection pool. Statements stick to what SQLite and
//! Postgres both run: upserts name the target table in their expressions, and no two-argument
//! MIN/MAX. [`Value::List`] binds a Postgres array, so only Postgres-only code uses it.

pub mod postgres;
mod sqlite;

use std::ops::Deref;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Text(String),
    Blob(Vec<u8>),
    List(Vec<Value>),
}

macro_rules! from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(v: $t) -> Self {
                Value::Int(v as i64)
            }
        }
    )*};
}
from_int!(i64, i32, u32, usize);

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Int(v as i64)
    }
}

impl From<&i64> for Value {
    fn from(v: &i64) -> Self {
        Value::Int(*v)
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Text(v)
    }
}

impl From<&String> for Value {
    fn from(v: &String) -> Self {
        Value::Text(v.clone())
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Text(v.to_string())
    }
}

impl From<Vec<u8>> for Value {
    fn from(v: Vec<u8>) -> Self {
        Value::Blob(v)
    }
}

impl From<&Vec<u8>> for Value {
    fn from(v: &Vec<u8>) -> Self {
        Value::Blob(v.clone())
    }
}

impl From<&[u8]> for Value {
    fn from(v: &[u8]) -> Self {
        Value::Blob(v.to_vec())
    }
}

impl From<&[u8; 32]> for Value {
    fn from(v: &[u8; 32]) -> Self {
        Value::Blob(v.to_vec())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Value::Null, Into::into)
    }
}

impl Value {
    pub fn list<T: Into<Value>>(items: impl IntoIterator<Item = T>) -> Self {
        Value::List(items.into_iter().map(Into::into).collect())
    }
}

/// `args![a, b]`: statement arguments, each converted with `Value::from`.
macro_rules! args {
    ($($v:expr),* $(,)?) => {
        &[$($crate::sql::Value::from($v)),*] as &[$crate::sql::Value]
    };
}
pub(crate) use args;

pub trait FromValue: Sized {
    fn from_value(value: &Value) -> Result<Self>;
}

impl FromValue for i64 {
    fn from_value(value: &Value) -> Result<Self> {
        match value {
            Value::Int(i) => Ok(*i),
            other => bail!("expected an integer, got {other:?}"),
        }
    }
}

impl FromValue for i32 {
    fn from_value(value: &Value) -> Result<Self> {
        Ok(i32::try_from(i64::from_value(value)?)?)
    }
}

impl FromValue for u32 {
    fn from_value(value: &Value) -> Result<Self> {
        Ok(u32::try_from(i64::from_value(value)?)?)
    }
}

impl FromValue for bool {
    fn from_value(value: &Value) -> Result<Self> {
        Ok(i64::from_value(value)? != 0)
    }
}

impl FromValue for String {
    fn from_value(value: &Value) -> Result<Self> {
        match value {
            Value::Text(s) => Ok(s.clone()),
            other => bail!("expected text, got {other:?}"),
        }
    }
}

impl FromValue for Vec<u8> {
    fn from_value(value: &Value) -> Result<Self> {
        match value {
            Value::Blob(b) => Ok(b.clone()),
            other => bail!("expected a blob, got {other:?}"),
        }
    }
}

impl FromValue for [u8; 32] {
    fn from_value(value: &Value) -> Result<Self> {
        Vec::<u8>::from_value(value)?.try_into().map_err(|_| anyhow!("expected 32 bytes"))
    }
}

impl<T: FromValue> FromValue for Option<T> {
    fn from_value(value: &Value) -> Result<Self> {
        match value {
            Value::Null => Ok(None),
            other => T::from_value(other).map(Some),
        }
    }
}

#[derive(Debug)]
pub struct Row(Vec<Value>);

impl Row {
    pub fn get<T: FromValue>(&self, column: usize) -> Result<T> {
        let value = self.0.get(column).with_context(|| format!("no column {column}"))?;
        T::from_value(value).with_context(|| format!("column {column}"))
    }
}

pub trait Conn: Send {
    /// Runs one statement and returns how many rows it changed.
    fn execute(&self, sql: &str, args: &[Value]) -> Result<u64>;
    fn query(&self, sql: &str, args: &[Value]) -> Result<Vec<Row>>;
    /// Runs statements that take no arguments, separated by semicolons.
    fn batch(&self, sql: &str) -> Result<()>;
    /// Opens the transaction a group of writes commits in.
    fn begin_write(&self) -> Result<()>;
    /// Whether the connection is gone and must be replaced.
    fn is_broken(&self) -> bool {
        false
    }

    fn query_opt(&self, sql: &str, args: &[Value]) -> Result<Option<Row>> {
        Ok(self.query(sql, args)?.into_iter().next())
    }

    fn query_one(&self, sql: &str, args: &[Value]) -> Result<Row> {
        self.query_opt(sql, args)?.ok_or_else(|| anyhow!("the query returned no row"))
    }

    fn exists(&self, sql: &str, args: &[Value]) -> Result<bool> {
        Ok(self.query_opt(sql, args)?.is_some())
    }
}

impl<C: Conn + ?Sized> Conn for Box<C> {
    fn execute(&self, sql: &str, args: &[Value]) -> Result<u64> {
        (**self).execute(sql, args)
    }
    fn query(&self, sql: &str, args: &[Value]) -> Result<Vec<Row>> {
        (**self).query(sql, args)
    }
    fn batch(&self, sql: &str) -> Result<()> {
        (**self).batch(sql)
    }
    fn begin_write(&self) -> Result<()> {
        (**self).begin_write()
    }
    fn is_broken(&self) -> bool {
        (**self).is_broken()
    }
}

/// Runs `work` in a transaction on `conn`: committed when it succeeds, rolled back when it fails.
pub fn transaction<T>(conn: &dyn Conn, work: impl FnOnce() -> Result<T>) -> Result<T> {
    conn.batch("BEGIN")?;
    let result = work().and_then(|value| conn.batch("COMMIT").map(|()| value));
    if result.is_err() {
        let _ = conn.batch("ROLLBACK");
    }
    result
}

/// `?first, ?first+1, …` for `count` arguments, for an `IN (…)` list or a row of `VALUES`.
pub fn placeholders(first: usize, count: usize) -> String {
    (first..first + count).map(|n| format!("?{n}")).collect::<Vec<_>>().join(", ")
}

pub type Opener = Arc<dyn Fn() -> Result<Box<dyn Conn>> + Send + Sync>;

struct PoolState {
    idle: Vec<Box<dyn Conn>>,
    open: usize,
}

/// Connections opened on demand and kept for reuse. Past `max_open`, a caller waits a moment for one
/// to come back and then opens one more anyway: code that holds a connection may need a second one
/// (a locked vault's commit reads the deletion epoch), and waiting forever there would deadlock.
pub struct Pool {
    open: Opener,
    state: Mutex<PoolState>,
    freed: Condvar,
    max_open: usize,
    max_idle: usize,
}

const POOL_WAIT: Duration = Duration::from_secs(2);

impl Pool {
    pub fn new(open: Opener, max_open: usize, max_idle: usize) -> Self {
        Self { open, state: Mutex::new(PoolState { idle: Vec::new(), open: 0 }), freed: Condvar::new(), max_open, max_idle }
    }

    pub fn get(&self) -> Result<Lease<'_>> {
        let mut state = self.state.lock().unwrap();
        let full = |s: &mut PoolState| s.idle.is_empty() && s.open >= self.max_open;
        if full(&mut state) {
            state = self.freed.wait_timeout_while(state, POOL_WAIT, full).unwrap().0;
        }
        if let Some(conn) = state.idle.pop() {
            return Ok(Lease { pool: self, conn: Some(conn) });
        }
        if state.open >= self.max_open {
            tracing::warn!(open = state.open, "every database connection is busy; opening one more");
        }
        state.open += 1;
        drop(state);
        match (self.open)() {
            Ok(conn) => Ok(Lease { pool: self, conn: Some(conn) }),
            Err(e) => {
                self.state.lock().unwrap().open -= 1;
                self.freed.notify_one();
                Err(e)
            }
        }
    }

    fn give_back(&self, conn: Box<dyn Conn>) {
        let mut state = self.state.lock().unwrap();
        if conn.is_broken() || state.idle.len() >= self.max_idle || state.open > self.max_open {
            state.open -= 1;
        } else {
            state.idle.push(conn);
        }
        drop(state);
        self.freed.notify_one();
    }
}

pub struct Lease<'a> {
    pool: &'a Pool,
    conn: Option<Box<dyn Conn>>,
}

impl Deref for Lease<'_> {
    type Target = dyn Conn;

    fn deref(&self) -> &Self::Target {
        &**self.conn.as_ref().expect("leased")
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            self.pool.give_back(conn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_statements_run_on_sqlite() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let conn: &dyn Conn = &conn;
        conn.batch("CREATE TABLE t (k TEXT PRIMARY KEY, n INTEGER NOT NULL, b BLOB)").unwrap();
        for _ in 0..2 {
            conn.execute(
                "INSERT INTO t (k, n, b) VALUES (?1, ?2, ?3) ON CONFLICT (k) DO UPDATE SET n = t.n + ?2",
                args!["a", 5, Some(vec![1u8, 2])],
            )
            .unwrap();
        }
        let row = conn.query_one("SELECT n, b, k IS NOT NULL FROM t WHERE k = ?1", args!["a"]).unwrap();
        assert_eq!(row.get::<i64>(0).unwrap(), 10);
        assert_eq!(row.get::<Option<Vec<u8>>>(1).unwrap(), Some(vec![1, 2]));
        assert!(row.get::<bool>(2).unwrap());
        assert!(conn.query_opt("SELECT n FROM t WHERE k = ?1", args!["z"]).unwrap().is_none());
        assert_eq!(postgres::numbered("SELECT ?1, ?12 WHERE x = '?'"), "SELECT $1, $12 WHERE x = '?'");
    }
}
