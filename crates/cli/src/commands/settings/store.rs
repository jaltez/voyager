//! Reading and writing the editable settings TOML while preserving keys the
//! TUI does not expose (custom sections, cache/politeness values, provider
//! flags, etc.).

use std::path::Path;

use vygr_core::VygrError;

/// Load a TOML table, treating a missing or empty file as an empty table.
pub fn read_table(path: &Path) -> Result<toml::Table, VygrError> {
    match std::fs::read_to_string(path) {
        Ok(raw) if raw.trim().is_empty() => Ok(toml::Table::new()),
        Ok(raw) => toml::from_str::<toml::Table>(&raw)
            .map_err(|e| VygrError::Config(format!("{} is not valid TOML: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(e) => Err(VygrError::Io(e)),
    }
}

/// Serialize and write the table, creating parent directories when needed.
pub fn write_table(path: &Path, table: &toml::Table) -> Result<(), VygrError> {
    let body = toml::to_string_pretty(table)
        .map_err(|e| VygrError::Config(format!("serializing config {}: {e}", path.display())))?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(VygrError::Io)?;
    }
    std::fs::write(path, body).map_err(VygrError::Io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_empty_files_are_empty_tables() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing.toml");
        assert!(read_table(&missing).unwrap().is_empty());

        let empty = tmp.path().join("empty.toml");
        std::fs::write(&empty, "  \n").unwrap();
        assert!(read_table(&empty).unwrap().is_empty());
    }

    #[test]
    fn invalid_toml_is_a_config_error() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("bad.toml");
        std::fs::write(&path, "default_provider = [").unwrap();
        let err = read_table(&path).unwrap_err();
        assert_eq!(err.exit_code(), 3);
        assert!(err.to_string().contains("not valid TOML"), "{err}");
    }

    #[test]
    fn write_creates_parents_and_roundtrips_preserving_unknown_keys() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested").join("config.toml");
        let mut table = toml::Table::new();
        table.insert("default_provider".into(), "ddgs".into());
        let mut custom = toml::Table::new();
        custom.insert("keep".into(), "yes".into());
        table.insert("custom".into(), toml::Value::Table(custom));
        write_table(&path, &table).unwrap();
        let loaded = read_table(&path).unwrap();
        assert_eq!(loaded["custom"]["keep"].as_str(), Some("yes"));
    }
}
