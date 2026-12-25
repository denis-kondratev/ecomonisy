use std::fmt;

use crate::{GoodsError, LedgerError};

/// Ошибка, после которой продолжать прогон нельзя.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SimError {
    Money(LedgerError),
    Goods(GoodsError),
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Money(error) => error.fmt(f),
            Self::Goods(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for SimError {}

impl From<LedgerError> for SimError {
    fn from(error: LedgerError) -> Self {
        Self::Money(error)
    }
}

impl From<GoodsError> for SimError {
    fn from(error: GoodsError) -> Self {
        Self::Goods(error)
    }
}
