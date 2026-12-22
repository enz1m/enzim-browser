use super::*;
use rusqlite::Connection;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "enzim-import-test-{}-{}",
            std::process::id(),
            crate::browser::next_tab_key()
        ));
        enzui_security::secure_dir::ensure_private_dir(&path).expect("private fixture");
        Self(path)
    }
    fn dir(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(&path).expect("fixture directory");
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn fingerprint(path: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(path)
        .expect("source files")
        .map(|e| {
            let e = e.expect("entry");
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).expect("source bytes"),
            )
        })
        .collect()
}
fn source(path: PathBuf, family: Family) -> Source {
    Source {
        browser: "Fixture".into(),
        name: "Research".into(),
        path,
        family: Some(family),
    }
}
fn literal(bytes: &[u8]) -> Vec<u8> {
    let mut out = b"mozLz40\0".to_vec();
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.push((bytes.len().min(15) as u8) << 4);
    if bytes.len() >= 15 {
        let mut rest = bytes.len() - 15;
        while rest >= 255 {
            out.push(255);
            rest -= 255;
        }
        out.push(rest as u8);
    }
    out.extend_from_slice(bytes);
    out
}
#[test]
fn import_chromium_snapshot_reads_committed_wal_epochs_folders_and_engines_without_source_writes() {
    let scratch = Scratch::new();
    let profile = scratch.dir("chromium");
    std::fs::write(profile.join("Bookmarks"),br#"{"roots":{"bookmark_bar":{"type":"folder","name":"Bookmarks bar","children":[{"type":"folder","name":"Work","children":[{"type":"url","name":"Documentation","url":"https://example.org/docs"},{"type":"url","name":"Unsafe","url":"javascript:alert(1)"}]}]},"other":{"type":"folder","name":"Other","children":[]}}}"#).expect("bookmarks");
    let history = Connection::open(profile.join("History")).expect("history");
    history.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE urls(id INTEGER PRIMARY KEY,url TEXT,title TEXT,hidden INTEGER); CREATE TABLE visits(id INTEGER PRIMARY KEY,url INTEGER,visit_time INTEGER,transition INTEGER);
    INSERT INTO urls VALUES(1,'https://example.org/docs','Documentation',0),(2,'https://hidden.example','Hidden',1),(3,'chrome://settings','Internal',0);
    INSERT INTO visits VALUES(1,1,13344473600123000,536870913),(2,1,13344473600456000,536870920),(3,2,13344473600123000,536870913),(4,1,13344473600123000,536870915),(5,3,13344473600123000,536870913);").expect("WAL visits");
    let web = Connection::open(profile.join("Web Data")).expect("engines");
    web.execute_batch("CREATE TABLE keywords(short_name TEXT,url TEXT,search_url_post_params TEXT DEFAULT ''); INSERT INTO keywords(short_name,url) VALUES('Custom','https://search.example/?q={searchTerms}'),('Unsafe','http://search.example/?q={searchTerms}'),('Dynamic','{google:baseURL}search?q={searchTerms}');INSERT INTO keywords VALUES('POST engine','https://post.example/?q={searchTerms}','body=required');").expect("engine rows");
    let before = fingerprint(&profile);
    assert!(before.contains_key("History-wal"));
    let data = prepare(
        source(profile.clone(), Family::Chromium),
        &scratch.dir("snapshots"),
    )
    .expect("preview");
    assert_eq!(data.bookmarks.len(), 1);
    assert_eq!(data.bookmarks[0].folders, ["Bookmarks bar", "Work"]);
    assert_eq!(
        data.history
            .iter()
            .map(|v| v.visited_at)
            .collect::<Vec<_>>(),
        [1_700_000_000_456, 1_700_000_000_123]
    );
    assert!(data.history.iter().all(|v| v.container.is_none()));
    assert_eq!(data.engines.len(), 1);
    assert_eq!(
        data.engines[0].template,
        "https://search.example/?q={query}"
    );
    assert!(data.notes.is_empty(), "{:?}", data.notes);
    assert_eq!(fingerprint(&profile), before);
    assert_eq!(
        std::fs::read_dir(scratch.0.join("snapshots"))
            .expect("cleanup")
            .count(),
        0
    );
}
#[test]
fn import_rejects_symlinked_databases_and_bounded_lz4_failures() {
    use std::os::unix::fs::symlink;
    let scratch = Scratch::new();
    let profile = scratch.dir("profile");
    let target = scratch.0.join("outside");
    std::fs::write(&target, b"not a database").expect("target");
    symlink(&target, profile.join("History")).expect("symlink");
    let data =
        prepare(source(profile, Family::Chromium), &scratch.dir("snapshots")).expect("preview");
    assert!(data.history.is_empty());
    assert_eq!(
        std::fs::read(&target).expect("unchanged"),
        b"not a database"
    );
    let input = b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert_eq!(
        super::read::decompress_moz(&literal(input)).expect("literals"),
        input
    );
    let mut back = b"mozLz40\0".to_vec();
    back.extend(15u32.to_le_bytes());
    back.extend([
        0x33, b'a', b'b', b'c', 3, 0, 0x50, b'1', b'2', b'3', b'4', b'5',
    ]);
    assert_eq!(
        super::read::decompress_moz(&back).expect("overlapping back reference"),
        b"abcabcabca12345"
    );
    for invalid in [
        b"bad".to_vec(),
        b"mozLz40\0\xff\xff\xff\x7f".to_vec(),
        b"mozLz40\0\x04\0\0\0\0\0\0".to_vec(),
        b"mozLz40\0\x04\0\0\0\x40x".to_vec(),
    ] {
        assert!(super::read::decompress_moz(&invalid).is_err());
    }
}
#[test]
fn a_bookmarks_file_keeps_its_folders_and_only_web_addresses() {
    let scratch = Scratch::new();
    let path = scratch.0.join("bookmarks.html");
    std::fs::write(
        &path,
        r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<!-- <A HREF="https://comment.example/">No</A> -->
<H1>Bookmarks Menu</H1>
<DL><p>
    <DT><H3 ADD_DATE="1">Work &amp; Play</H3>
    <DL><p>
        <DT><A HREF="https://a.example/?x=1&amp;y=2" ICON="data:a>b">Tom &#39;n&#x27; Jerry</A>
        <DT><A HREF="javascript:alert(1)">Script</A>
        <DT><H3>Inner</H3>
        <DL><p>
            <dt><a add_date="2" href='https://b.example/'></a>
        </DL><p>
    </DL><p>
    <DT><A HREF="https://c.example/">Plain & simple</A>
</DL><p>
"#,
    )
    .expect("bookmarks file");
    let source = from_file(&path).remove(0);
    let found = prepare(source, &scratch.dir("snapshots")).expect("preview");
    let found = found
        .bookmarks
        .iter()
        .map(|b| (b.url.as_str(), b.title.as_str(), b.folders.join("/")))
        .collect::<Vec<_>>();
    assert_eq!(
        found,
        [
            (
                "https://a.example/?x=1&y=2",
                "Tom 'n' Jerry",
                "Work & Play".to_owned()
            ),
            (
                "https://b.example/",
                "https://b.example/",
                "Work & Play/Inner".to_owned()
            ),
            ("https://c.example/", "Plain & simple", String::new()),
        ]
    );
}
