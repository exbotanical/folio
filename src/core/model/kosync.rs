/// A reading position that a `KOReader` device reported for a document.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    /// The document's `KOReader` partial MD5 digest.
    pub document: String,
    /// `KOReader`'s position string, such as an `XPointer`.
    pub progress: String,
    pub percentage: f64,
    pub device: String,
    pub device_id: String,
    /// Seconds since the Unix epoch.
    pub timestamp: i64,
}
