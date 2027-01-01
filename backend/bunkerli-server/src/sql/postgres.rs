//! Postgres connections behind the blocking [`Conn`] interface. The client runs on a small runtime
//! of its own, and a caller waits for each round trip on a plain channel, so a connection can be used
//! from any thread, including one of the server's async workers (as SQLite already is). Statements
//! are prepared once per connection and kept.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, mpsc};

use anyhow::{Result, anyhow, bail};
use bytes::BytesMut;
use tokio::runtime::Handle;
use tokio_postgres::types::{IsNull, Kind, ToSql, Type, to_sql_checked};
use tokio_postgres::{Client, NoTls, Statement};

use super::{Conn, Opener, Row, Value};

const MAX_STATEMENTS: usize = 512;

pub struct Connector {
    config: tokio_postgres::Config,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Connector {
    pub fn new(url: &str) -> Result<Arc<Self>> {
        let config: tokio_postgres::Config = url.parse().map_err(|e| anyhow!("Storage:Database is not a Postgres URL: {e}"))?;
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("postgres").enable_all().build()?;
        Ok(Arc::new(Self { config, runtime: Some(runtime) }))
    }

    fn handle(&self) -> &Handle {
        self.runtime.as_ref().expect("runtime").handle()
    }

    pub fn connect(&self) -> Result<PgConn> {
        let config = self.config.clone();
        let client = run(self.handle(), async move {
            let (client, connection) = config.connect(NoTls).await?;
            tokio::spawn(async move {
                if let Err(e) = connection.await {
                    tracing::warn!(error = %e, "a Postgres connection ended");
                }
            });
            Ok::<_, tokio_postgres::Error>(client)
        })?
        .map_err(pg_error)?;
        Ok(PgConn { client: Arc::new(client), handle: self.handle().clone(), statements: Mutex::new(HashMap::new()) })
    }

    pub fn opener(self: &Arc<Self>) -> Opener {
        let connector = self.clone();
        Arc::new(move || Ok(Box::new(connector.connect()?) as Box<dyn Conn>))
    }
}

impl Drop for Connector {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

fn run<T: Send + 'static>(handle: &Handle, work: impl Future<Output = T> + Send + 'static) -> Result<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    handle.spawn(async move {
        let _ = tx.send(work.await);
    });
    rx.recv().map_err(|_| anyhow!("the Postgres runtime stopped"))
}

fn pg_error(e: tokio_postgres::Error) -> anyhow::Error {
    match e.as_db_error() {
        Some(db) if *db.code() == tokio_postgres::error::SqlState::DISK_FULL => {
            anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::StorageFull)).context(format!("postgres: {}", db.message()))
        }
        Some(db) => anyhow!("postgres: {} ({})", db.message(), db.code().code()),
        None => anyhow!("postgres: {e}"),
    }
}

/// `?N` placeholders as Postgres's `$N`, leaving quoted text alone.
pub fn numbered(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if c == '\'' {
            quoted = !quoted;
        }
        if c == '?' && !quoted && chars.peek().is_some_and(char::is_ascii_digit) {
            out.push('$');
        } else {
            out.push(c);
        }
    }
    out
}

pub struct PgConn {
    client: Arc<Client>,
    handle: Handle,
    statements: Mutex<HashMap<String, Statement>>,
}

impl PgConn {
    fn statement(&self, sql: &str) -> Result<Statement> {
        if let Some(statement) = self.statements.lock().unwrap().get(sql) {
            return Ok(statement.clone());
        }
        let (client, text) = (self.client.clone(), numbered(sql));
        let statement = run(&self.handle, async move { client.prepare(&text).await })?.map_err(pg_error)?;
        let mut statements = self.statements.lock().unwrap();
        if statements.len() >= MAX_STATEMENTS {
            statements.clear();
        }
        statements.insert(sql.to_string(), statement.clone());
        Ok(statement)
    }
}

impl Conn for PgConn {
    fn execute(&self, sql: &str, args: &[Value]) -> Result<u64> {
        let (statement, client, args) = (self.statement(sql)?, self.client.clone(), args.to_vec());
        run(&self.handle, async move {
            let refs: Vec<&(dyn ToSql + Sync)> = args.iter().map(|a| a as &(dyn ToSql + Sync)).collect();
            client.execute(&statement, &refs).await
        })?
        .map_err(pg_error)
    }

    fn query(&self, sql: &str, args: &[Value]) -> Result<Vec<Row>> {
        let (statement, client, args) = (self.statement(sql)?, self.client.clone(), args.to_vec());
        let rows = run(&self.handle, async move {
            let refs: Vec<&(dyn ToSql + Sync)> = args.iter().map(|a| a as &(dyn ToSql + Sync)).collect();
            client.query(&statement, &refs).await
        })?
        .map_err(pg_error)?;
        rows.iter().map(|row| Ok(Row((0..row.len()).map(|i| decode(row, i)).collect::<Result<_>>()?))).collect()
    }

    fn batch(&self, sql: &str) -> Result<()> {
        let (client, sql) = (self.client.clone(), sql.to_string());
        run(&self.handle, async move { client.batch_execute(&sql).await })?.map_err(pg_error)
    }

    fn begin_write(&self) -> Result<()> {
        self.batch("BEGIN")
    }

    fn is_broken(&self) -> bool {
        self.client.is_closed()
    }
}

fn decode(row: &tokio_postgres::Row, i: usize) -> Result<Value> {
    fn get<'a, T: tokio_postgres::types::FromSql<'a>>(row: &'a tokio_postgres::Row, i: usize) -> Result<Option<T>> {
        row.try_get::<_, Option<T>>(i).map_err(pg_error)
    }
    let ty = row.columns()[i].type_();
    Ok(match *ty {
        Type::INT8 => get::<i64>(row, i)?.map_or(Value::Null, Value::Int),
        Type::INT4 => get::<i32>(row, i)?.map_or(Value::Null, |v| Value::Int(v.into())),
        Type::INT2 => get::<i16>(row, i)?.map_or(Value::Null, |v| Value::Int(v.into())),
        Type::BOOL => get::<bool>(row, i)?.map_or(Value::Null, |v| Value::Int(v.into())),
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME => get::<String>(row, i)?.map_or(Value::Null, Value::Text),
        Type::BYTEA => get::<Vec<u8>>(row, i)?.map_or(Value::Null, Value::Blob),
        _ => bail!("column {i} is {ty}; cast it to BIGINT, TEXT or BYTEA"),
    })
}

impl ToSql for Value {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
        match self {
            Value::Null => Ok(IsNull::Yes),
            Value::Int(i) => match *ty {
                Type::INT8 => i.to_sql(ty, out),
                Type::INT4 => i32::try_from(*i)?.to_sql(ty, out),
                Type::INT2 => i16::try_from(*i)?.to_sql(ty, out),
                Type::BOOL => (*i != 0).to_sql(ty, out),
                _ => Err(format!("an integer cannot be sent as {ty}").into()),
            },
            Value::Text(s) => match *ty {
                Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => s.to_sql(ty, out),
                _ => Err(format!("text cannot be sent as {ty}").into()),
            },
            Value::Blob(b) if *ty == Type::BYTEA => b.to_sql(ty, out),
            Value::Blob(_) => Err(format!("bytes cannot be sent as {ty}").into()),
            Value::List(items) if matches!(ty.kind(), Kind::Array(_)) => items.to_sql(ty, out),
            Value::List(_) => Err(format!("a list cannot be sent as {ty}").into()),
        }
    }

    fn accepts(_: &Type) -> bool {
        true
    }

    to_sql_checked!();
}
