/// The key of a stored location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, sqlx::Type)]
#[sqlx(transparent)]
pub struct LocationId(pub i64);

/// A place that holds physical items, nested under its parent, such as a shelf in a bookcase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub parent: Option<LocationId>,
    pub name: String,
}
