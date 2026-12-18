//! Pure Rust binary for Apotek Pahala (see ../../DECISIONS.md).
#![allow(clippy::collapsible_if)]
#![allow(clippy::type_complexity)]
#![allow(clippy::unnecessary_sort_by)]
#![allow(clippy::manual_is_multiple_of)]
#![allow(clippy::unnecessary_cast)]
#![allow(clippy::needless_range_loop)]
#![allow(clippy::redundant_closure)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::manual_clamp)]
#![allow(clippy::question_mark)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::field_reassign_with_default)]
#![allow(clippy::option_if_let_else)]

mod auth;
mod batch_a;
mod batch_b;
mod batch_c;
mod batch_d;
mod batch_e;
mod batch_f;
mod batch_ml;
mod batch_seed;
mod config;
mod export;
mod native;
mod schema;
mod units;

use std::net::SocketAddr;

use axum::serve::ListenerExt;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s == "seed").unwrap_or(false) {
        batch_seed::cli_seed(&args[2..]).await;
        return;
    }
    if let Ok(log_path) = std::env::var("RUST_ANYTHING_FALLBACK_LOG") {
        if !log_path.is_empty() {
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_path);
        }
    }
    if let Err(e) = batch_seed::startup_ensure_and_seed().await {
        eprintln!(
            "Gagal menyiapkan data aktual. Pastikan folder datasets/real tersedia. Database dibiarkan kosong agar tidak menampilkan data demonstrasi. ({e})"
        );
    }
    let app = units::router();
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| {
            config::env_or("APOTEK_PORT", "8000")
                .parse()
                .unwrap_or(8000)
        });
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port)))
        .await
        .expect("binding the port");
    let listener = listener.tap_io(|tcp| {
        let _ = tcp.set_nodelay(true);
    });
    let serving = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    tokio::select! {
        served = std::future::IntoFuture::into_future(serving) => served.expect("serving"),
        () = async {
            shutdown_signal().await;
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        } => {}
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("a SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
