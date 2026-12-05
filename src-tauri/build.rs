fn main() {
    for key in [
        "TIMEKEEPER_COGNITO_REGION",
        "TIMEKEEPER_COGNITO_POOL_ID",
        "TIMEKEEPER_COGNITO_CLIENT_ID",
        "TIMEKEEPER_SYNC_URL",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    tauri_build::build()
}
