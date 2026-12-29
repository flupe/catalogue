//! Who can change what.

use jiff::civil::date;

use super::*;
use crate::{
    engine::Graph,
    formula::{Condition, Formula},
    store::Transaction,
};

/// Runs `f` with an empty catalogue, where Lucas and Peio are in `@cinema`, but not
/// Ana.
fn world(f: impl Fn(&Transaction)) {
    let mut db = store::open_in_memory().unwrap().get().unwrap();
    let db = db.transaction().unwrap().into();
    for user in ["lucas", "peio"] {
        store::set_groups(&db, user, &["@cinema".parse().unwrap()]).unwrap();
    }
    f(&db);
}

/// Does something as this user.
fn as_user<T>(db: &Transaction, user: &str, f: impl Fn(&Editor) -> Result<T>) -> Result<T> {
    let person = format!("~{user}").parse().unwrap();
    let load = || Graph::load(db, date(2026, 1, 1)).unwrap();
    let mut graph = load();
    let result = f(&Editor::new(&Viewer::new(db, &graph, person))?);
    // Whatever was changed, updating the graph is the same as loading it again.
    graph.update(db.changes()?);
    assert_eq!(graph, load());
    result
}

fn tag(key: &str, owner: &str, readers: &[&str]) -> Object {
    Object {
        title: key.into(),
        owner: owner.parse().unwrap(),
        readers: readers.iter().map(|r| r.parse().unwrap()).collect(),
        creator: "lucas".into(),
        created: date(2026, 1, 1),
        content: Content::Tag {
            key: key.parse().unwrap(),
        },
    }
}

fn not_found<T>(result: Result<T>) -> bool {
    matches!(result, Err(Error::NotFound))
}

fn refused<T>(result: Result<T>) -> bool {
    matches!(result, Err(Error::Invalid(_)))
}

#[test]
fn visitors_change_nothing() {
    world(|db| {
        for person in [Person::Public, Person::SignedUsers] {
            let graph = Graph::load(db, date(2026, 1, 1)).unwrap();
            let viewer = Viewer::new(db, &graph, person);
            assert!(not_found(Editor::new(&viewer).map(|_| ())));
        }
    });
}

#[test]
fn only_owners_change_an_object() {
    world(|db| {
        let shared = tag("shared", "@cinema", &["users"]);
        let id = as_user(db, "lucas", |lucas| lucas.add(&shared, "")).unwrap();
        // Ana can see it, but that's all.
        assert!(as_user(db, "ana", |ana| Ok(ana.viewer.get(id).is_some())).unwrap());
        assert!(not_found(as_user(db, "ana", |ana| {
            ana.replace(id, 1, &tag("mine", "~ana", &[]), "")
        })));
        assert!(not_found(as_user(db, "ana", |ana| ana.delete(id))));
        assert!(refused(as_user(db, "ana", |ana| ana.tag(id, id))));
        // Nor can she act for the group, or for someone else.
        assert!(refused(as_user(db, "ana", |ana| ana.add(&shared, ""))));
        assert!(refused(as_user(db, "ana", |ana| {
            ana.add(&tag("gift", "~lucas", &[]), "")
        })));

        as_user(db, "peio", |peio| peio.delete(id)).unwrap();
        assert!(not_found(as_user(db, "ana", |ana| ana.restore(id))));
        as_user(db, "peio", |peio| peio.restore(id)).unwrap();

        // Only what is in the trash, and theirs, can be deleted for good.
        as_user(db, "peio", |peio| peio.empty_trash(&[id])).unwrap();
        assert!(as_user(db, "peio", |peio| Ok(peio.owned(id).is_ok())).unwrap());
        as_user(db, "peio", |peio| peio.delete(id)).unwrap();
        as_user(db, "ana", |ana| ana.empty_trash(&[id])).unwrap();
        let in_trash = || as_user(db, "peio", |peio| Ok(peio.trash().count())).unwrap();
        assert_eq!(in_trash(), 1);
        as_user(db, "peio", |peio| peio.empty_trash(&[id])).unwrap();
        assert_eq!(in_trash(), 0);
    });
}

#[test]
fn changes_made_meanwhile_are_not_lost() {
    world(|db| {
        let id = as_user(db, "lucas", |lucas| {
            lucas.add(&tag("films", "@cinema", &[]), "")
        })
        .unwrap();
        // Both open the form, then both save.
        let version = as_user(db, "lucas", |lucas| Ok(lucas.owned(id)?.version)).unwrap();
        as_user(db, "peio", |peio| {
            peio.replace(id, version, &tag("movies", "@cinema", &[]), "")
        })
        .unwrap();
        let late = |version| {
            as_user(db, "lucas", |lucas| {
                lucas.replace(id, version, &tag("cinema", "@cinema", &[]), "")
            })
        };
        assert!(refused(late(version)));
        late(version + 1).unwrap();
    });
}

#[test]
fn queries_only_mention_what_their_owner_can_see() {
    world(|db| {
        as_user(db, "lucas", |lucas| {
            let secret = lucas.add(&tag("secret", "~lucas", &[]), "")?;
            let query = |owner: &str| Object {
                content: Content::Query {
                    key: "query".parse().unwrap(),
                    formula: Formula::Is(Condition::Under(secret)),
                    open: false,
                },
                ..tag("query", owner, &[])
            };
            lucas.add(&query("~lucas"), "")?;
            // The group could read the results, and so guess what is in the tag.
            assert!(refused(lucas.add(&query("@cinema"), "")));
            Ok(())
        })
        .unwrap();
    });
}

#[test]
fn the_sidebar_shows_a_visible_tag() {
    world(|db| {
        let sidebar = |user| {
            as_user(db, user, |editor| {
                Ok(editor.viewer.sidebar_tag()?.map(|tag| tag.id))
            })
            .unwrap()
        };
        let choose = |user, id| as_user(db, user, |editor| editor.set_sidebar(Some(id)));
        let shared = as_user(db, "peio", |e| e.add(&tag("a", "~peio", &["users"]), "")).unwrap();
        let secret = as_user(db, "peio", |e| e.add(&tag("b", "~peio", &[]), "")).unwrap();

        choose("lucas", shared).unwrap();
        assert_eq!(sidebar("lucas"), Some(shared));
        assert_eq!(sidebar("peio"), None);
        assert!(not_found(choose("lucas", secret)));

        // Not while it's in the trash, nor once it's deleted for good.
        as_user(db, "peio", |e| e.delete(shared)).unwrap();
        assert_eq!(sidebar("lucas"), None);
        as_user(db, "peio", |e| e.restore(shared)).unwrap();
        assert_eq!(sidebar("lucas"), Some(shared));
        as_user(db, "peio", |e| e.delete(shared)).unwrap();
        as_user(db, "peio", |e| e.empty_trash(&[shared])).unwrap();
        assert_eq!(sidebar("lucas"), None);
    });
}
