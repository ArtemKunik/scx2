/*! Generates the Kotlin bindings for the Android app.
 *
 * Built only with the `uniffi-cli` feature:
 * `cargo run --no-default-features --features uniffi-cli --bin uniffi-bindgen
 *  -- generate --library <libscx2.so> --language kotlin --out-dir <dir>`
 */
fn main() {
    uniffi::uniffi_bindgen_main();
}
