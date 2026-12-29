//! How our types are written in the database: as text.

use rusqlite::{
    Result, ToSql,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef},
};

use crate::{
    formula::Formula,
    model::{Key, Kind, Person},
};

/// For types that are written like they are shown.
macro_rules! sql_as_text {
    ($($type:ty),*) => {$(
        impl ToSql for $type {
            fn to_sql(&self) -> Result<ToSqlOutput<'_>> {
                Ok(self.to_string().into())
            }
        }

        impl FromSql for $type {
            fn column_result(value: ValueRef) -> FromSqlResult<Self> {
                value.as_str()?.parse().map_err(FromSqlError::other)
            }
        }
    )*};
}

sql_as_text!(Person, Key, Kind);

// A formula is stored as plain text in the DB
impl ToSql for Formula {
    fn to_sql(&self) -> Result<ToSqlOutput<'_>> {
        Ok(self.to_stored().into())
    }
}

impl FromSql for Formula {
    fn column_result(value: ValueRef) -> FromSqlResult<Self> {
        Self::from_stored(value.as_str()?).map_err(FromSqlError::other)
    }
}
