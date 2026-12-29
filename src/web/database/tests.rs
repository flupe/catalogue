//! The graph always follows the database.

use std::{env, fs, process, thread, time::Duration};

use jiff::ToSpan;

use super::*;
use crate::{
    engine::View,
    model::{Content, Object, Person},
    store,
};

/// Runs `f` with an empty catalogue. It's in a file, because there is only one connection
/// to a database in memory, so nothing would happen at the same time.
fn with_database(name: &str, f: impl AsyncFnOnce(Database)) {
    let folder = env::temp_dir().join(format!("catalogue-{name}-{}", process::id()));
    fs::create_dir(&folder).unwrap();
    let pool = store::open(&folder.join("test.db")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(f(Database::new(pool).unwrap()));
    fs::remove_dir_all(&folder).unwrap();
}

/// Adds a public bookmark.
fn add(db: &Transaction, graph: &Graph) -> Result<(), Error> {
    let bookmark = Object {
        title: "Example".into(),
        owner: Person::Public,
        readers: vec![],
        creator: "lucas".into(),
        created: graph.today,
        content: Content::Bookmark {
            url: "https://example.org".parse().unwrap(),
        },
    };
    store::add(db, &bookmark, "")?;
    Ok(())
}

/// How many objects there are, in the database and in the graph.
async fn count(database: &Database) -> (usize, usize) {
    let count = |db: &Transaction, graph: &Graph| {
        // Even if something is saved meanwhile, both must stay as they were at the start.
        thread::sleep(Duration::from_micros(500));
        let saved = store::everything(db)?.objects.len();
        Ok::<_, Error>((saved, View::new(graph, &Person::Public).all().count()))
    };
    database.read(count).await.unwrap()
}

#[test]
fn changes_are_in_both_at_once() {
    const CHANGES: usize = 200;
    with_database("changes", async |database| {
        // Many reads, so that some happen in the middle of a change.
        let read = async |database: Database| {
            loop {
                let (saved, in_graph) = count(&database).await;
                assert_eq!(saved, in_graph);
                if saved == CHANGES {
                    break;
                }
            }
        };
        let readers: Vec<_> = (0..4)
            .map(|_| tokio::spawn(read(database.clone())))
            .collect();
        for i in 1..=CHANGES {
            database.write(add).await.unwrap();
            assert_eq!(count(&database).await, (i, i));
        }
        for reader in readers {
            reader.await.unwrap();
        }

        let cancelled = |db: &Transaction, graph: &Graph| {
            add(db, graph)?;
            Err::<(), _>(Error::NotFound)
        };
        assert!(database.write(cancelled).await.is_err());
        assert_eq!(count(&database).await, (CHANGES, CHANGES));
    });
}

#[test]
fn the_day_changes() {
    with_database("day", async |database| {
        let become_old = || {
            let mut graph = database.graph.write().unwrap();
            let yesterday = graph.today - 1.day();
            *graph = Graph::load(&database.pool.get().unwrap(), yesterday).unwrap();
        };
        let date = |_: &Transaction, graph: &Graph| Ok::<_, Error>(graph.today);
        become_old();
        assert_eq!(database.write(date).await.unwrap(), today());
        become_old();
        assert_eq!(database.read(date).await.unwrap(), today());
    });
}

#[test]
fn a_failed_update_is_repaired() {
    with_database("repair", async |database| {
        database.write(add).await.unwrap();
        let graph = database.graph.clone();
        let failure = thread::spawn(move || {
            let mut graph = graph.write().unwrap();
            *graph =
                Graph::load(&store::open_in_memory().unwrap().get().unwrap(), today()).unwrap();
            panic!("on purpose, with a wrong graph");
        });
        assert!(failure.join().is_err());
        assert_eq!(count(&database).await, (1, 1));
    });
}
