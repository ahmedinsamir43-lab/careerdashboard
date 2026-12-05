use serde::Serialize;

/// Einheitlicher Fehler für alle Tauri-Commands. Wird als `{ code, message }` serialisiert,
/// damit das Frontend Fehler typisiert anzeigen kann. Interne Details (Pfade, SQL) werden
/// nur in der Nachricht ausgegeben, nie als ausführbare Daten zurückgespielt.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Datenbankfehler: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Ungültige Eingabe: {0}")]
    Validation(String),
    #[error("Nicht gefunden: {0}")]
    NotFound(String),
    #[error("Ein-/Ausgabefehler: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON-Fehler: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Internal(String),
}

impl AppError {
    fn code(&self) -> &'static str {
        match self {
            AppError::Db(e) => match e.sqlite_error_code() {
                Some(rusqlite::ErrorCode::ConstraintViolation) => "constraint",
                _ => "db",
            },
            AppError::Validation(_) => "validation",
            AppError::NotFound(_) => "not_found",
            AppError::Io(_) => "io",
            AppError::Json(_) => "json",
            AppError::Internal(_) => "internal",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("code", self.code())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

pub type AppResult<T> = Result<T, AppError>;

pub fn validation<T>(msg: impl Into<String>) -> AppResult<T> {
    Err(AppError::Validation(msg.into()))
}
