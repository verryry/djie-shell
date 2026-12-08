//! Runtime tokio bersama untuk memanggil fungsi async djie-core dari UI GTK.
//!
//! Pola: `glib::spawn_future_local(async move { let r = rt::run(async move { core_call().await }).await; ... })`
//! — pekerjaan jalan di tokio, hasilnya kembali ke thread GTK.

use std::future::Future;
use std::sync::OnceLock;

pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("djie-core")
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

/// Jalankan future di tokio dan tunggu hasilnya dari executor mana pun (mis. glib).
pub async fn run<F, T>(f: F) -> T
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    match runtime().spawn(f).await {
        Ok(v) => v,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

/// Jalankan fungsi blocking (mis. baca file besar) di thread pool tokio.
pub async fn blocking<F, T>(f: F) -> T
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    match runtime().spawn_blocking(f).await {
        Ok(v) => v,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}
