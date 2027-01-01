//! Scoped threads, or on `wasm32` (one thread, no spawning) the same calls run in place.

#[cfg(not(target_arch = "wasm32"))]
pub use std::thread::scope;

#[cfg(target_arch = "wasm32")]
pub use inline::scope;

#[cfg(target_arch = "wasm32")]
mod inline {
    use std::marker::PhantomData;

    pub struct Scope<'scope, 'env: 'scope>(PhantomData<&'scope mut &'env ()>);

    pub struct Joined<T>(T);

    impl<T> Joined<T> {
        pub fn join(self) -> std::thread::Result<T> {
            Ok(self.0)
        }
    }

    impl<'scope, 'env> Scope<'scope, 'env> {
        pub fn spawn<F, T>(&'scope self, work: F) -> Joined<T>
        where
            F: FnOnce() -> T + Send + 'scope,
            T: Send + 'scope,
        {
            Joined(work())
        }
    }

    pub fn scope<'env, F, T>(work: F) -> T
    where
        F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T,
    {
        work(&Scope(PhantomData))
    }
}
