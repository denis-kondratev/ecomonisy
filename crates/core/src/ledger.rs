//! Счета одной валюты. Деньги меняются только через методы `Ledger`.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Сумма в минимальных единицах валюты.
pub type Money = i64;

/// Минимальных единиц в одной монете. Ядро считает только в единицах, монеты нужны тем, кто показывает суммы.
/// Единица нарочно мелкая: за 30 лет цены падают в тысячи раз и не должны упереться в округление.
pub const COIN: Money = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Issue { to: AccountId, amount: Money },
    Transfer { from: AccountId, to: AccountId, amount: Money },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LedgerError {
    NegativeAmount(Money),
    UnknownAccount(AccountId),
    InsufficientFunds { account: AccountId, balance: Money, amount: Money },
    Overflow,
    Imbalance { accounts: i128, issued: i128, last: Option<Operation> },
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NegativeAmount(amount) => write!(f, "отрицательная сумма {amount}"),
            Self::UnknownAccount(id) => write!(f, "нет счёта {}", id.0),
            Self::InsufficientFunds { account, balance, amount } => {
                write!(f, "на счёте {} есть {balance}, нужно {amount}", account.0)
            }
            Self::Overflow => write!(f, "сумма не помещается в счёт"),
            Self::Imbalance { accounts, issued, last } => write!(
                f,
                "деньги не сходятся: на счетах {accounts}, выпущено {issued}, последняя операция {last:?}"
            ),
        }
    }
}

impl std::error::Error for LedgerError {}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ledger {
    balances: Vec<Money>,
    issued: i128,
    last: Option<Operation>,
}

impl Ledger {
    pub fn open_account(&mut self) -> AccountId {
        let id = u32::try_from(self.balances.len()).expect("слишком много счетов");
        self.balances.push(0);
        AccountId(id)
    }

    pub fn balance(&self, id: AccountId) -> Result<Money, LedgerError> {
        self.balances.get(id.0 as usize).copied().ok_or(LedgerError::UnknownAccount(id))
    }

    pub fn balances(&self) -> &[Money] {
        &self.balances
    }

    /// Чистая эмиссия за всё время.
    pub fn issued(&self) -> i128 {
        self.issued
    }

    /// Эмиссия: единственный способ создать деньги, пока нет банков.
    pub fn issue(&mut self, to: AccountId, amount: Money) -> Result<(), LedgerError> {
        check_amount(amount)?;
        let balance = self.balance(to)?.checked_add(amount).ok_or(LedgerError::Overflow)?;
        self.balances[to.0 as usize] = balance;
        self.issued += i128::from(amount);
        self.last = Some(Operation::Issue { to, amount });
        Ok(())
    }

    /// Перевод. При ошибке ни один счёт не меняется.
    pub fn transfer(&mut self, from: AccountId, to: AccountId, amount: Money) -> Result<(), LedgerError> {
        check_amount(amount)?;
        let from_balance = self.balance(from)?;
        let to_balance = self.balance(to)?;
        if from_balance < amount {
            return Err(LedgerError::InsufficientFunds { account: from, balance: from_balance, amount });
        }
        if from != to {
            let credited = to_balance.checked_add(amount).ok_or(LedgerError::Overflow)?;
            self.balances[from.0 as usize] = from_balance - amount;
            self.balances[to.0 as usize] = credited;
        }
        self.last = Some(Operation::Transfer { from, to, amount });
        Ok(())
    }

    /// Проверка из раздела 15: сумма счетов равна чистой эмиссии.
    pub fn verify(&self) -> Result<(), LedgerError> {
        let accounts = self.balances.iter().map(|&b| i128::from(b)).sum();
        if accounts == self.issued {
            Ok(())
        } else {
            Err(LedgerError::Imbalance { accounts, issued: self.issued, last: self.last })
        }
    }
}

fn check_amount(amount: Money) -> Result<(), LedgerError> {
    if amount < 0 { Err(LedgerError::NegativeAmount(amount)) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_accounts() -> (Ledger, AccountId, AccountId) {
        let mut ledger = Ledger::default();
        let a = ledger.open_account();
        let b = ledger.open_account();
        ledger.issue(a, 100).unwrap();
        (ledger, a, b)
    }

    #[test]
    fn transfer_keeps_total() {
        let (mut ledger, a, b) = two_accounts();
        ledger.transfer(a, b, 30).unwrap();
        ledger.transfer(a, a, 70).unwrap();
        assert_eq!(ledger.balances(), [70, 30]);
        ledger.verify().unwrap();
    }

    #[test]
    fn failed_operations_change_nothing() {
        let (mut ledger, a, b) = two_accounts();
        ledger.issue(b, Money::MAX).unwrap();
        assert!(matches!(ledger.transfer(b, a, -1), Err(LedgerError::NegativeAmount(-1))));
        assert!(matches!(ledger.transfer(a, b, 101), Err(LedgerError::InsufficientFunds { .. })));
        assert_eq!(ledger.transfer(a, b, 1), Err(LedgerError::Overflow));
        assert_eq!(ledger.issue(b, 1), Err(LedgerError::Overflow));
        assert!(matches!(ledger.transfer(a, AccountId(9), 1), Err(LedgerError::UnknownAccount(_))));
        assert_eq!(ledger.balances(), [100, Money::MAX]);
        ledger.verify().unwrap();
    }

    #[test]
    fn verify_reports_last_operation() {
        let (mut ledger, a, b) = two_accounts();
        ledger.transfer(a, b, 5).unwrap();
        ledger.balances[0] += 1;
        let Err(LedgerError::Imbalance { last, .. }) = ledger.verify() else {
            panic!("ошибка не найдена");
        };
        assert_eq!(last, Some(Operation::Transfer { from: a, to: b, amount: 5 }));
    }
}
