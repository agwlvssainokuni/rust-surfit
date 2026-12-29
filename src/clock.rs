//! 所要時間を測る時計。
//!
//! `wasm32-unknown-unknown` には標準ライブラリの時計がなく、`std::time::Instant::now` は
//! panic する。そこでは、組み込む側が渡す関数 `surfit.now`（ミリ秒）を使う。

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub(crate) use std::time::Instant;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub(crate) use host::Instant;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod host {
    use std::time::Duration;

    #[link(wasm_import_module = "surfit")]
    unsafe extern "C" {
        safe fn now() -> f64;
    }

    pub(crate) struct Instant(f64);

    impl Instant {
        pub(crate) fn now() -> Self {
            Self(now())
        }

        pub(crate) fn elapsed(&self) -> Duration {
            Duration::try_from_secs_f64((now() - self.0) / 1e3).unwrap_or_default()
        }
    }
}
