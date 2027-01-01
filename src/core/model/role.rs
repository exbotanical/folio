/// A MARC relator code that names an agent's part in a work, an edition, or an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, sqlx::Type)]
pub enum Role {
    #[sqlx(rename = "aut")]
    Author,
    #[sqlx(rename = "att")]
    AttributedName,
    #[sqlx(rename = "dub")]
    DubiousAuthor,
    #[sqlx(rename = "com")]
    Compiler,
    #[sqlx(rename = "edc")]
    EditorOfCompilation,
    #[sqlx(rename = "edt")]
    Editor,
    #[sqlx(rename = "trl")]
    Translator,
    #[sqlx(rename = "abr")]
    Abridger,
    #[sqlx(rename = "win")]
    WriterOfIntroduction,
    #[sqlx(rename = "wpr")]
    WriterOfPreface,
    #[sqlx(rename = "wfw")]
    WriterOfForeword,
    #[sqlx(rename = "waw")]
    WriterOfAfterword,
    #[sqlx(rename = "ill")]
    Illustrator,
    #[sqlx(rename = "pnc")]
    Penciller,
    #[sqlx(rename = "ink")]
    Inker,
    #[sqlx(rename = "clr")]
    Colorist,
    #[sqlx(rename = "ltr")]
    Letterer,
    #[sqlx(rename = "nrt")]
    Narrator,
    #[sqlx(rename = "fmo")]
    FormerOwner,
}
