// Build script: runs before the project is compiled.
//
// `sqlx::migrate!` copies the SQL files from /migrations into the program at
// compile time. This line tells Cargo to rebuild whenever a migration file is
// added or changed, so `cargo run` always uses the latest migrations.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
