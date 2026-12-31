use super::*;
use charted_doc::*;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::Arc;

fn rect() -> Polygon {
    Polygon::from_rect(0.0, 0.0, 10.0, 10.0)
}

/// One page per entry; each entry is a list of lines; each line is one script and words.
fn doc_of(id: &str, pages: &[&[&str]]) -> ChartedDoc {
    let mut doc = ChartedDoc::new(id, ProcessingMode::Best, "test");
    doc.detected_languages = vec!["en".into()];
    for (pi, lines) in pages.iter().enumerate() {
        let ls = lines
            .iter()
            .map(|t| Line {
                words: t
                    .split(' ')
                    .map(|w| {
                        let script = if w.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
                            Script::Han
                        } else if w.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c)) {
                            Script::Thai
                        } else {
                            Script::Latin
                        };
                        Word::new(w, rect(), 0.99, script)
                    })
                    .collect(),
                polygon: rect(),
                direction: TextDirection::Ltr,
                original_text: None,
            })
            .collect();
        doc.pages.push(Page {
            index: pi as u32,
            width: 100,
            height: 100,
            dpi: None,
            orientation_degrees: 0,
            image: None,
            blocks: vec![Block::text_block(BlockKind::Text, rect(), ls)],
        });
    }
    doc
}

struct Fixture {
    dir: tempfile::TempDir,
    lib: Library,
    now: Arc<AtomicI64>,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let now = Arc::new(AtomicI64::new(1_000_000));
    let counter = Arc::new(AtomicUsize::new(0));
    let (n2, c2) = (now.clone(), counter.clone());
    let opts = Options {
        clock: Arc::new(move || n2.load(Ordering::SeqCst)),
        id_generator: Arc::new(move || Ok(format!("scan{}", c2.fetch_add(1, Ordering::SeqCst)))),
        retention_days: 30,
    };
    let lib = Library::open_with(dir.path(), opts).unwrap();
    Fixture { dir, lib, now }
}

fn add(f: &mut Fixture, title: &str, pages: &[&[&str]]) -> ScanId {
    let doc = doc_of("d", pages);
    f.lib
        .create_scan(NewScan {
            title,
            doc: &doc,
            files: vec![
                NewFile {
                    kind: FileKind::Original,
                    name: "page1.jpg",
                    bytes: b"orig-bytes",
                },
                NewFile {
                    kind: FileKind::Page,
                    name: "p0.png",
                    bytes: b"page-bytes",
                },
            ],
        })
        .unwrap()
}

fn ids(hits: &[SearchHit]) -> Vec<String> {
    hits.iter().map(|h| h.scan_id.0.clone()).collect()
}

#[test]
fn create_get_list_and_load_round_trip() {
    let mut f = fixture();
    let id = add(
        &mut f,
        "Electricity bill",
        &[&["Amount due 120"], &["Thank you"]],
    );
    let info = f.lib.get(&id).unwrap();
    assert_eq!(info.title, "Electricity bill");
    assert_eq!(info.page_count, 2);
    assert_eq!(info.languages, vec!["en"]);
    assert_eq!(info.deleted_at, None);
    assert_eq!(f.lib.list(ListFilter::Active).unwrap().len(), 1);
    let doc = f.lib.load_doc(&id).unwrap();
    assert_eq!(doc.page_text(0).unwrap(), "Amount due 120");
    assert_eq!(
        f.lib
            .read_file(&id, FileKind::Original, "page1.jpg")
            .unwrap(),
        b"orig-bytes"
    );
}

#[test]
fn list_is_newest_first() {
    let mut f = fixture();
    let a = add(&mut f, "old", &[&["x"]]);
    f.now.store(2_000_000, Ordering::SeqCst);
    let b = add(&mut f, "new", &[&["y"]]);
    let l = f.lib.list(ListFilter::Active).unwrap();
    assert_eq!(
        l.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
        vec![b, a]
    );
}

#[test]
fn search_is_case_insensitive_and_supports_prefixes() {
    let mut f = fixture();
    let a = add(&mut f, "bill", &[&["Electricity bill for March"]]);
    let _b = add(&mut f, "other", &[&["Grocery list"]]);
    assert_eq!(
        ids(&f.lib.search("electricity", 10).unwrap()),
        vec![a.0.clone()]
    );
    assert_eq!(ids(&f.lib.search("elect", 10).unwrap()), vec![a.0.clone()]);
    assert_eq!(
        ids(&f.lib.search("bill march", 10).unwrap()),
        vec![a.0.clone()]
    );
    assert!(f.lib.search("nothing here", 10).unwrap().is_empty());
    let hit = &f.lib.search("march", 10).unwrap()[0];
    assert_eq!(hit.page, 0);
    assert!(
        hit.snippet
            .contains(&format!("{SNIPPET_START}March{SNIPPET_END}")),
        "{}",
        hit.snippet
    );
}

#[test]
fn search_reports_the_right_page() {
    let mut f = fixture();
    add(&mut f, "multi", &[&["alpha"], &["beta"], &["gamma delta"]]);
    let hits = f.lib.search("delta", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].page, 2);
}

#[test]
fn search_works_in_arabic_cyrillic_and_ignores_latin_accents() {
    let mut f = fixture();
    let ar = add(&mut f, "ar", &[&["فاتورة الكهرباء"]]);
    let ru = add(&mut f, "ru", &[&["Счёт за электричество"]]);
    assert_eq!(
        ids(&f.lib.search("الكهرباء", 10).unwrap()),
        vec![ar.0.clone()]
    );
    assert_eq!(
        ids(&f.lib.search("электричество", 10).unwrap()),
        vec![ru.0.clone()]
    );
    // Latin accents are ignored by search.
    let es = add(&mut f, "es", &[&["año pasado"]]);
    assert_eq!(ids(&f.lib.search("año", 10).unwrap()), vec![es.0.clone()]);
    assert_eq!(ids(&f.lib.search("ano", 10).unwrap()), vec![es.0.clone()]);
}

#[test]
fn search_handles_chinese_and_thai_without_spaces() {
    let mut f = fixture();
    let zh = add(&mut f, "zh", &[&["增值税发票 金额一百元"]]);
    let th = add(&mut f, "th", &[&["ใบเสร็จรับเงินค่าไฟฟ้า"]]);
    // Three or more characters: trigram index, matched mid-word.
    assert_eq!(
        ids(&f.lib.search("税发票", 10).unwrap()),
        vec![zh.0.clone()]
    );
    assert_eq!(ids(&f.lib.search("รับเงิน", 10).unwrap()), vec![th.0.clone()]);
    // Short terms fall back to substring search.
    assert_eq!(ids(&f.lib.search("发票", 10).unwrap()), vec![zh.0.clone()]);
    let hit = &f.lib.search("发票", 10).unwrap()[0];
    assert!(
        hit.snippet
            .contains(&format!("{SNIPPET_START}发票{SNIPPET_END}")),
        "{}",
        hit.snippet
    );
    assert!(f.lib.search("不存在", 10).unwrap().is_empty());
}

#[test]
fn hostile_queries_never_error() {
    let mut f = fixture();
    add(&mut f, "x", &[&["hello world"]]);
    for q in [
        "\"",
        "\"hello",
        "hello OR",
        "*",
        "NEAR(",
        "a AND",
        "-",
        "(",
        ")",
        "col:val",
        "%",
        "_",
        "'; DROP TABLE scans;--",
        " ",
        "",
    ] {
        assert!(f.lib.search(q, 10).is_ok(), "query {q:?} errored");
    }
    assert_eq!(f.lib.list(ListFilter::Active).unwrap().len(), 1);
    // FTS operators are plain text, not syntax.
    assert!(f.lib.search("hello OR", 10).unwrap().is_empty());
}

#[test]
fn trash_hides_from_list_and_search_and_restore_brings_back() {
    let mut f = fixture();
    let id = add(&mut f, "bill", &[&["secret words"]]);
    f.lib.trash(&id).unwrap();
    assert!(f.lib.list(ListFilter::Active).unwrap().is_empty());
    assert_eq!(f.lib.list(ListFilter::Trashed).unwrap().len(), 1);
    assert!(f.lib.search("secret", 10).unwrap().is_empty());
    // Files remain while in the trash.
    assert!(f
        .lib
        .read_file(&id, FileKind::Original, "page1.jpg")
        .is_ok());
    f.lib.restore(&id).unwrap();
    assert_eq!(f.lib.list(ListFilter::Active).unwrap().len(), 1);
    assert_eq!(f.lib.search("secret", 10).unwrap().len(), 1);
    // Trashing twice is harmless; unknown ids are an error.
    f.lib.trash(&id).unwrap();
    f.lib.trash(&id).unwrap();
    assert!(matches!(
        f.lib.trash(&ScanId("nope".into())),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn purge_expired_respects_the_retention_period() {
    let mut f = fixture();
    let old = add(&mut f, "old", &[&["one"]]);
    let recent = add(&mut f, "recent", &[&["two"]]);
    let kept = add(&mut f, "kept", &[&["three"]]);
    f.lib.trash(&old).unwrap();
    f.now.fetch_add(20 * 86_400, Ordering::SeqCst);
    f.lib.trash(&recent).unwrap();
    f.now.fetch_add(11 * 86_400, Ordering::SeqCst); // old: 31 days, recent: 11 days
    assert_eq!(f.lib.purge_expired().unwrap(), 1);
    assert!(matches!(f.lib.get(&old), Err(Error::NotFound(_))));
    assert!(f.lib.get(&recent).is_ok());
    assert!(f.lib.get(&kept).is_ok());
    assert!(!f.dir.path().join("scans").join(&old.0).exists());
    assert!(f.dir.path().join("scans").join(&recent.0).exists());
}

#[test]
fn empty_trash_removes_rows_files_and_index_entries() {
    let mut f = fixture();
    let a = add(&mut f, "a", &[&["findable"]]);
    let b = add(&mut f, "b", &[&["findable too"]]);
    f.lib.trash(&a).unwrap();
    assert_eq!(f.lib.empty_trash().unwrap(), 1);
    assert!(!f.dir.path().join("scans").join(&a.0).exists());
    assert_eq!(
        ids(&f.lib.search("findable", 10).unwrap()),
        vec![b.0.clone()]
    );
    // The index really dropped the old rows (no ghost hits after restoring nothing).
    let pages: i64 = f
        .lib
        .conn()
        .query_row("SELECT COUNT(*) FROM pages", [], |r| r.get(0))
        .unwrap();
    assert_eq!(pages, 1);
}

#[test]
fn delete_permanently_works_for_active_scans_too() {
    let mut f = fixture();
    let id = add(&mut f, "x", &[&["bye"]]);
    f.lib.delete_permanently(&id).unwrap();
    assert!(matches!(f.lib.get(&id), Err(Error::NotFound(_))));
    assert!(f.lib.search("bye", 5).unwrap().is_empty());
}

#[test]
fn corrections_reach_the_search_index_through_update_doc() {
    let mut f = fixture();
    let id = add(&mut f, "bill", &[&["Amount due 1O0"]]);
    assert!(f.lib.search("100", 10).unwrap().is_empty());
    let mut doc = f.lib.load_doc(&id).unwrap();
    doc.correct_word(0, 0, 0, 2, "100").unwrap();
    f.now.fetch_add(60, Ordering::SeqCst);
    f.lib.update_doc(&id, &doc).unwrap();
    assert_eq!(ids(&f.lib.search("100", 10).unwrap()), vec![id.0.clone()]);
    assert!(f.lib.search("1O0", 10).unwrap().is_empty());
    assert_eq!(f.lib.get(&id).unwrap().updated_at, 1_000_060);
    // The recognizer's original text survives next to the correction.
    let again = f.lib.load_doc(&id).unwrap();
    assert_eq!(again.pages[0].blocks[0].lines[0].words[2].text, "1O0");
}

#[test]
fn unsafe_file_names_are_rejected_and_leave_nothing_behind() {
    let mut f = fixture();
    let doc = doc_of("d", &[&["x"]]);
    for bad in [
        "../evil", "a/b", "a\\b", "..", ".hidden", "", "na me", "x\0y",
    ] {
        let r = f.lib.create_scan(NewScan {
            title: "t",
            doc: &doc,
            files: vec![NewFile {
                kind: FileKind::Original,
                name: bad,
                bytes: b"x",
            }],
        });
        assert!(matches!(r, Err(Error::BadName(_))), "{bad:?} was accepted");
    }
    assert!(f.lib.list(ListFilter::Active).unwrap().is_empty());
    assert_eq!(
        std::fs::read_dir(f.dir.path().join("scans"))
            .unwrap()
            .count(),
        0
    );
    assert!(f
        .lib
        .read_file(&ScanId("scan0".into()), FileKind::Page, "../../library.db")
        .is_err());
}

#[test]
fn invalid_documents_are_refused() {
    let mut f = fixture();
    let mut doc = doc_of("d", &[&["x"]]);
    doc.pages[0].blocks[0].lines[0].words[0].confidence = 7.0;
    let r = f.lib.create_scan(NewScan {
        title: "t",
        doc: &doc,
        files: vec![],
    });
    assert!(matches!(r, Err(Error::Doc(_))));
    assert!(f.lib.list(ListFilter::Active).unwrap().is_empty());
}

#[test]
fn an_id_collision_fails_without_touching_the_existing_scan() {
    let mut f = fixture();
    let doc = doc_of("d", &[&["x"]]);
    let id = f
        .lib
        .create_scan(NewScan {
            title: "first",
            doc: &doc,
            files: vec![NewFile {
                kind: FileKind::Original,
                name: "keep.jpg",
                bytes: b"precious",
            }],
        })
        .unwrap();
    f.lib.opts_id_generator_for_test(&id.0);
    let r = f.lib.create_scan(NewScan {
        title: "dup",
        doc: &doc,
        files: vec![NewFile {
            kind: FileKind::Original,
            name: "dup.jpg",
            bytes: b"x",
        }],
    });
    assert!(matches!(r, Err(Error::Io(_))));
    assert_eq!(
        f.lib
            .read_file(&id, FileKind::Original, "keep.jpg")
            .unwrap(),
        b"precious"
    );
    assert!(f.lib.read_file(&id, FileKind::Original, "dup.jpg").is_err());
    assert_eq!(f.lib.get(&id).unwrap().title, "first");
}

#[test]
fn a_failed_database_insert_removes_the_files_it_wrote() {
    let mut f = fixture();
    let doc = doc_of("d", &[&["x"]]);
    // Break the database so the INSERT fails after the files are on disk.
    f.lib.conn().execute_batch("DROP TABLE exports;").unwrap();
    let r = f.lib.create_scan(NewScan {
        title: "t",
        doc: &doc,
        files: vec![NewFile {
            kind: FileKind::Export,
            name: "a.pdf",
            bytes: b"x",
        }],
    });
    assert!(matches!(r, Err(Error::Db(_))));
    assert_eq!(
        std::fs::read_dir(f.dir.path().join("scans"))
            .unwrap()
            .count(),
        0
    );
    let scans: i64 = f
        .lib
        .conn()
        .query_row("SELECT COUNT(*) FROM scans", [], |r| r.get(0))
        .unwrap();
    assert_eq!(scans, 0); // the transaction rolled back
}

#[test]
fn exports_tags_and_settings() {
    let mut f = fixture();
    let id = add(&mut f, "x", &[&["text"]]);
    f.lib.add_export(&id, "scan.pdf", b"%PDF").unwrap();
    f.lib.add_export(&id, "scan.txt", b"text").unwrap();
    f.lib.add_export(&id, "scan.pdf", b"%PDF-2").unwrap(); // replaces, no duplicate row
    assert_eq!(f.lib.list_exports(&id).unwrap().len(), 2);
    assert_eq!(
        f.lib.read_file(&id, FileKind::Export, "scan.pdf").unwrap(),
        b"%PDF-2"
    );
    f.lib.set_tags(&id, &["tax", "home", "tax"]).unwrap();
    assert_eq!(f.lib.tags(&id).unwrap(), vec!["home", "tax"]);
    f.lib.set_tags(&id, &[]).unwrap();
    assert!(f.lib.tags(&id).unwrap().is_empty());
    assert_eq!(f.lib.setting("lock").unwrap(), None);
    f.lib.set_setting("lock", "off").unwrap();
    f.lib.set_setting("lock", "on").unwrap();
    assert_eq!(f.lib.setting("lock").unwrap().as_deref(), Some("on"));
}

#[test]
fn rename_changes_title_only() {
    let mut f = fixture();
    let id = add(&mut f, "Scan 21 Dec", &[&["x"]]);
    f.lib.rename(&id, "Electricity bill").unwrap();
    assert_eq!(f.lib.get(&id).unwrap().title, "Electricity bill");
    assert!(matches!(
        f.lib.rename(&ScanId("zz".into()), "t"),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn library_survives_reopen_and_rejects_a_newer_database() {
    let dir = tempfile::tempdir().unwrap();
    let id = {
        let mut lib = Library::open(dir.path()).unwrap();
        let doc = doc_of("d", &[&["persisted text"]]);
        lib.create_scan(NewScan {
            title: "keep",
            doc: &doc,
            files: vec![],
        })
        .unwrap()
    };
    let lib = Library::open(dir.path()).unwrap();
    assert_eq!(lib.get(&id).unwrap().title, "keep");
    assert_eq!(lib.search("persisted", 5).unwrap().len(), 1);
    // Real ids from the default generator are valid UUIDs and unique.
    assert_eq!(id.0.len(), 36);
    drop(lib);

    let conn = rusqlite::Connection::open(dir.path().join("library.db")).unwrap();
    conn.pragma_update(None, "user_version", 99).unwrap();
    drop(conn);
    assert!(matches!(
        Library::open(dir.path()),
        Err(Error::FutureSchema(99))
    ));
}

#[test]
fn limit_is_respected() {
    let mut f = fixture();
    for i in 0..5 {
        add(&mut f, &format!("s{i}"), &[&["common word"]]);
    }
    assert_eq!(f.lib.search("common", 3).unwrap().len(), 3);
    assert!(f.lib.search("common", 0).unwrap().is_empty());
}

#[test]
fn lock_encrypts_everything_and_unlock_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    Library::open(root).unwrap().set_setting("secret", "findmeplease").unwrap();
    std::fs::create_dir_all(root.join("scans/a/original")).unwrap();
    std::fs::write(root.join("scans/a/original/page-1"), b"findmeplease").unwrap();
    let key = [7u8; 32];
    let has = |p: &str| {
        std::fs::read(root.join(p)).unwrap().windows(12).any(|w| w == b"findmeplease")
    };

    crate::convert(root, None, Some(key)).unwrap();
    assert!(!has("library.db") && !has("scans/a/original/page-1"));
    assert!(Library::open(root).is_err());
    assert!(Library::open_keyed(root, Options::default(), Some([8; 32])).is_err());
    let lib = Library::open_keyed(root, Options::default(), Some(key)).unwrap();
    assert_eq!(lib.setting("secret").unwrap().as_deref(), Some("findmeplease"));
    drop(lib);

    // A wrong key changes nothing.
    assert!(crate::convert(root, Some([8; 32]), None).is_err());
    // Neither does an interrupted, unfinished conversion.
    std::fs::create_dir_all(root.join(".convert/scans")).unwrap();
    Library::open_keyed(root, Options::default(), Some(key)).unwrap();
    assert!(!root.join(".convert").exists());

    crate::convert(root, Some(key), None).unwrap();
    assert!(has("scans/a/original/page-1"));
    let lib = Library::open(root).unwrap();
    assert_eq!(lib.setting("secret").unwrap().as_deref(), Some("findmeplease"));
}

#[test]
fn scans_and_search_survive_locking() {
    let mut f = fixture();
    let id = add(&mut f, "Bill", &[&["water meter año"]]);
    let Fixture { dir, lib, .. } = f;
    drop(lib);
    let key = [3u8; 32];
    crate::convert(dir.path(), None, Some(key)).unwrap();
    let mut lib = Library::open_keyed(dir.path(), Options::default(), Some(key)).unwrap();
    assert_eq!(lib.search("ano", 10).unwrap().len(), 1);
    assert_eq!(lib.read_file(&id, FileKind::Original, "page1.jpg").unwrap(), b"orig-bytes");
    lib.rename(&id, "Gas").unwrap();
    drop(lib);
    crate::convert(dir.path(), Some(key), None).unwrap();
    let lib = Library::open(dir.path()).unwrap();
    assert_eq!(lib.get(&id).unwrap().title, "Gas");
    assert_eq!(lib.search("meter", 10).unwrap().len(), 1);
}
