use time::Date;

use super::item::ItemId;

/// The key of a stored loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, sqlx::Type)]
#[sqlx(transparent)]
pub struct LoanId(pub i64);

/// A loan of a physical item to a borrower; it is open until it has a return date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loan {
    pub item: ItemId,
    pub borrower: String,
    pub loaned_at: Date,
    pub due_at: Option<Date>,
    pub returned_at: Option<Date>,
}
