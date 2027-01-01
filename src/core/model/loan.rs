use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::ToSchema;

use super::item::ItemId;

time::serde::format_description!(pub calendar_date, Date, "[year]-[month]-[day]");

/// The key of a stored loan.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    sqlx::Type,
    Serialize,
    Deserialize,
    ToSchema,
)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct LoanId(pub i64);

/// A loan of a physical item to a borrower; it is open until it has a return date. Dates are
/// written `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Loan {
    pub item: ItemId,
    pub borrower: String,
    #[serde(with = "calendar_date")]
    #[schema(value_type = String, format = Date)]
    pub loaned_at: Date,
    #[serde(default, with = "calendar_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    pub due_at: Option<Date>,
    #[serde(default, with = "calendar_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    pub returned_at: Option<Date>,
}
