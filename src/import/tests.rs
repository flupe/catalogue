use jiff::civil::date;

use super::*;
use crate::{engine::Graph, store, viewer::Viewer};

/// As Firefox writes it, with less attributes. Chrome does the same.
const FILE: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks Menu</H1>

<DL><p>
    <DT><A HREF="https://example.org/" ADD_DATE="1735128000">Example &amp;
      more</A>
    <DT><H3 ADD_DATE="1">Work</H3>
    <DD>About the folder
    <DL><p>
        <DT><H3>News</H3>
        <DL><p>
            <DT><A HREF="https://lwn.net/" TAGS="linux,kernel">LWN</A>
            <DD>Every Thursday
        </DL><p>
        <DT><A HREF="https://work.org/"></A>
    </DL><p>
    <HR>    <DT><H3 PERSONAL_TOOLBAR_FOLDER="true">Bookmarks Toolbar</H3>
    <DL><p>
        <DT><A HREF="javascript:alert(1)">Script</A>
        <DT><H3>News</H3>
        <DL><p>
            <DT><A HREF="https://news.org/">News</A>
            <DT><A HREF="https://lwn.net">LWN again</A>
        </DL><p>
    </DL><p>
</DL>
"#;

#[test]
fn reads_a_file() {
    let found = read(FILE);
    let summary: Vec<_> = found
        .iter()
        .map(|f| (&*f.title, f.folders.join("/"), &*f.description))
        .collect();
    let expected = [
        ("Example & more", "", ""),
        ("LWN", "Work/News", "Every Thursday"),
        ("", "Work", ""),
        ("Script", "", ""),
        ("News", "News", ""),
        ("LWN again", "News", ""),
    ];
    assert_eq!(summary, expected.map(|(t, f, d)| (t, f.to_owned(), d)));
    assert_eq!(found[1].tags, ["linux", "kernel"]);
    assert_eq!(found[0].added, Some(date(2024, 12, 25)));
    assert_eq!(read("not bookmarks <b>at all"), []);
}

#[test]
fn makes_tags_from_folders() {
    let mut db = store::open_in_memory().unwrap().get().unwrap();
    let db = store::Transaction::from(db.transaction().unwrap());
    let load = || Graph::load(&db, date(2026, 1, 1)).unwrap();
    let lucas: Person = "~lucas".parse().unwrap();
    let graph = load();
    let viewer = Viewer::new(&db, &graph, lucas.clone());
    Editor::new(&viewer).unwrap().add_homes().unwrap();
    // The second time changes nothing.
    for _ in 0..2 {
        let graph = load();
        let viewer = Viewer::new(&db, &graph, lucas.clone());
        let editor = Editor::new(&viewer).unwrap();
        let mut import = Import::new(&editor, vec![viewer.own_home().unwrap()], vec![]);
        import.add(&read(FILE), true).unwrap();
        let count = |text: &str| {
            let graph = load();
            let viewer = Viewer::new(&db, &graph, lucas.clone());
            let formula = viewer.parse(text).unwrap();
            viewer.search(&formula).unwrap().results.len()
        };
        assert_eq!(count("kind:bookmark"), 4);
        assert_eq!(count("child:home"), 5); // example.org, work, news-2, linux, kernel
        assert_eq!(count("child:work"), 2); // news, work.org
        assert_eq!(count("child:news"), 1);
        assert_eq!(count("child:news-2"), 2); // lwn.net is in both
        assert_eq!(count("child:linux and child:news"), 1);
        assert_eq!(count("before:2025-01-01"), 1);
    }
}
