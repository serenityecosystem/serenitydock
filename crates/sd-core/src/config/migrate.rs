//! Schema migrations, applied to the raw TOML table before it is deserialized.
//!
//! `STEPS[n]` upgrades a document from version `n + 1` to `n + 2`. Schema 1 is
//! the first release, so the list is empty for now; the runner and its tests
//! are in place so the first real migration is a one-line addition.

use toml::Table;

use super::schema::SCHEMA_VERSION;

type Step = fn(&mut Table);

const STEPS: &[Step] = &[];

const _: () = assert!(
    STEPS.len() as u32 + 1 == SCHEMA_VERSION,
    "one migration step per schema bump"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Migration {
    /// Already at the current version.
    Current,
    /// Upgraded from the given version.
    Upgraded { from: u32 },
    /// Written by a newer build. Loaded as far as possible, never overwritten.
    Newer { found: u32 },
}

/// Version stored in the document. A missing or unusable field counts as the
/// current version: older hand-written files simply omit it.
pub fn document_version(table: &Table) -> u32 {
    table
        .get("schema")
        .and_then(toml::Value::as_integer)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v >= 1)
        .unwrap_or(SCHEMA_VERSION)
}

pub fn migrate(table: &mut Table) -> Migration {
    run(table, STEPS, SCHEMA_VERSION)
}

fn run(table: &mut Table, steps: &[Step], target: u32) -> Migration {
    let found = document_version(table);
    if found > target {
        return Migration::Newer { found };
    }
    if found == target {
        return Migration::Current;
    }
    for step in &steps[(found - 1) as usize..(target - 1) as usize] {
        step(table);
    }
    table.insert("schema".into(), toml::Value::Integer(i64::from(target)));
    Migration::Upgraded { from: found }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Table {
        text.parse().unwrap()
    }

    #[test]
    fn missing_schema_is_treated_as_current() {
        let mut t = table("[notch]\nenabled = false\n");
        assert_eq!(migrate(&mut t), Migration::Current);
    }

    #[test]
    fn newer_document_is_reported() {
        let mut t = table("schema = 99\n");
        assert_eq!(migrate(&mut t), Migration::Newer { found: 99 });
    }

    #[test]
    fn garbage_schema_is_treated_as_current() {
        for text in ["schema = -3\n", "schema = \"two\"\n", "schema = 0\n"] {
            assert_eq!(document_version(&table(text)), SCHEMA_VERSION, "{text}");
        }
    }

    // Exercises the runner with made-up steps, since schema 1 has none yet.
    fn rename_height(t: &mut Table) {
        if let Some(v) = t.remove("bar_height") {
            t.insert("height".into(), v);
        }
    }
    fn add_flag(t: &mut Table) {
        t.insert("flag".into(), toml::Value::Boolean(true));
    }

    #[test]
    fn steps_run_in_order_from_the_found_version() {
        let mut t = table("schema = 1\nbar_height = 40\n");
        let result = run(&mut t, &[rename_height, add_flag], 3);
        assert_eq!(result, Migration::Upgraded { from: 1 });
        assert_eq!(t.get("height").and_then(toml::Value::as_integer), Some(40));
        assert_eq!(t.get("flag").and_then(toml::Value::as_bool), Some(true));
        assert_eq!(t.get("schema").and_then(toml::Value::as_integer), Some(3));

        let mut t = table("schema = 2\nbar_height = 40\n");
        run(&mut t, &[rename_height, add_flag], 3);
        assert!(
            t.contains_key("bar_height"),
            "step 1 must not run for a v2 document"
        );
        assert!(t.contains_key("flag"));
    }
}
