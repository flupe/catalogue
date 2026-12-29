//! What Prometheus can know about the site.
//!
//! It must never contain what people write, their names, or which objects they look at.
//! Without [`serve`], nothing is measured.

use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

use anyhow::Context;
use axum::{
    Router,
    extract::{MatchedPath, Request},
    http::Method,
    middleware::Next,
    response::Response,
    routing::get,
};
use metrics::{
    Unit, counter, describe_counter, describe_gauge, describe_histogram, gauge, histogram,
};
use metrics_exporter_prometheus::PrometheusBuilder;
use tokio::{net::TcpListener, time};

use crate::{engine::Graph, model::Kind};

const REQUESTS: &str = "http_request_duration_seconds";
const UPDATES: &str = "catalogue_update_duration_seconds";
const OBJECTS: &str = "catalogue_objects";
const TRASH: &str = "catalogue_trashed_objects";
const FAILURES: &str = "catalogue_group_refresh_failures_total";

/// In seconds: how many times took less than each of these.
const BUCKETS: [f64; 12] = [
    0.001, 0.0025, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 10.0,
];

/// Starts to measure, and gives the results at `/metrics` on another address than the
/// site. To be called before anything else, or the start would be missing.
pub async fn serve(address: SocketAddr) -> anyhow::Result<()> {
    let listener = TcpListener::bind(address)
        .await
        .with_context(|| format!("can't listen on {address} for the metrics"))?;
    let recorder = PrometheusBuilder::new()
        .set_buckets(&BUCKETS)?
        .install_recorder()?;
    describe_histogram!(REQUESTS, Unit::Seconds, "Time to answer a request.");
    describe_histogram!(
        UPDATES,
        Unit::Seconds,
        "Time to save a change and update the catalogue in memory. Pages wait meanwhile."
    );
    describe_gauge!(OBJECTS, "Number of objects, without the trash.");
    describe_gauge!(TRASH, "Number of objects in the trash.");
    describe_counter!(
        FAILURES,
        "How many times the login provider couldn't be asked about someone's groups."
    );
    // Otherwise, the first failure wouldn't be seen as a change.
    counter!(FAILURES).increment(0);
    let process = metrics_process::Collector::default();
    process.describe();

    let upkeep = recorder.clone();
    tokio::spawn(async move {
        // The measures are kept one by one until then.
        let mut interval = time::interval(Duration::from_secs(5));
        loop {
            interval.tick().await;
            upkeep.run_upkeep();
        }
    });
    let answer = async move || {
        process.collect();
        recorder.render()
    };
    let site = Router::new().route("/metrics", get(answer));
    tokio::spawn(async move { axum::serve(listener, site).await });
    Ok(())
}

/// Measures the time to answer a request.
pub async fn request(request: Request, next: Next) -> Response {
    let start = Instant::now();
    // Like `/o/{id}`: the real address could tell what people look at, and there would be
    // too many of them.
    let route = request.extensions().get::<MatchedPath>().cloned();
    let route = route.map_or("none".to_owned(), |path| path.as_str().to_owned());
    // Anyone can invent others.
    let method = match *request.method() {
        Method::GET => "GET",
        Method::HEAD => "HEAD",
        Method::POST => "POST",
        _ => "other",
    };
    let response = next.run(request).await;
    let status = response.status().as_u16().to_string();
    histogram!(REQUESTS, "route" => route, "method" => method, "status" => status)
        .record(start.elapsed());
    response
}

/// Something was changed, since `start`.
pub fn updated(graph: &Graph, start: Instant) {
    histogram!(UPDATES).record(start.elapsed());
    count(graph);
}

/// Counts the objects.
pub fn count(graph: &Graph) {
    for kind in [Kind::Bookmark, Kind::Tag, Kind::Query] {
        gauge!(OBJECTS, "kind" => kind.to_string()).set(graph.count(kind) as f64);
    }
    gauge!(TRASH).set(graph.count_trash() as f64);
}

pub fn group_refresh_failed() {
    counter!(FAILURES).increment(1);
}
