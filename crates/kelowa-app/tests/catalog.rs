//! Offline end-to-end catalog test. Pass a real gzip path for a distribution smoke test.
use kelowa_core::{Paths, model::Backend};
use kelowa_database::Database;

#[test]
fn imports_catalog_and_reopens_index() {
    use std::io::Write;
    let temp = tempfile::tempdir().unwrap();
    let paths = Paths {
        config_home: temp.path().join("config"),
        data_home: temp.path().join("data"),
        cache_home: temp.path().join("cache"),
    };
    paths.ensure().unwrap();
    let input = match std::env::var_os("KELOWA_TEST_APPSTREAM") {
        Some(path) => std::fs::read(path).unwrap(),
        None => {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gz.write_all(br#"<components><component type="desktop-application"><id>org.example.Editor</id><name>Editor</name><name xml:lang="fr">Editeur</name><summary>Draw &amp; edit</summary><releases><release version="2" date="2025-03-01"/><release version="1" date="2023-01-01"/></releases></component></components>"#).unwrap();
            gz.finish().unwrap()
        }
    };
    let entries = kelowa_catalog::parse_flathub(input.as_slice()).unwrap();
    assert!(!entries.is_empty());
    let expected = entries[0].clone();
    if expected.app_id == "org.example.Editor" {
        assert_eq!(
            (
                &expected.name[..],
                &expected.summary[..],
                &expected.version[..]
            ),
            ("Editor", "Draw & edit", "2")
        );
    }
    let db = Database::open(&paths.database_file()).unwrap();
    db.replace_backend_catalog(Backend::Flatpak, &entries)
        .unwrap();
    drop(db);
    let reopened = Database::open(&paths.database_file()).unwrap();
    eprintln!(
        "{} catalog entries indexed",
        reopened.catalog_count().unwrap()
    );
    assert!(!reopened.search(&expected.name, 64).unwrap().is_empty());
}
