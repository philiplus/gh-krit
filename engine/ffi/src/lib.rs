//! Packages the engine as one native library for the Kotlin and Swift clients.
//! What they can call is in `krit-core`'s `bindings.rs`.

krit_core::uniffi_reexport_scaffolding!();
