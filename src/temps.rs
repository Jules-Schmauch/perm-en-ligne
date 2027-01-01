//! L'heure, sur ordinateur comme dans le navigateur (où `std::time::Instant` n'existe pas).

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

#[cfg(not(target_arch = "wasm32"))]
pub fn epoque_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

#[cfg(target_arch = "wasm32")]
mod navigateur {
    use std::time::Duration;
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn maintenant() -> f64; // fourni par la page : Date.now() (ou plus précis)
    }
    pub fn epoque_ms() -> f64 {
        unsafe { maintenant() }
    }
    #[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
    pub struct Instant(f64);
    impl Instant {
        pub fn now() -> Instant {
            Instant(epoque_ms())
        }
        pub fn elapsed(&self) -> Duration {
            Duration::from_secs_f64(((epoque_ms() - self.0) / 1000.0).max(0.0))
        }
    }
    impl std::ops::Add<Duration> for Instant {
        type Output = Instant;
        fn add(self, d: Duration) -> Instant {
            Instant(self.0 + d.as_secs_f64() * 1000.0)
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub use navigateur::*;
