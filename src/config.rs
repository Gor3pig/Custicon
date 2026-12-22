use std::path::PathBuf;

pub const APP_ID: &str = "io.github.gor3pig.Custicon";
pub const APP_NAME: &str = "Custicon";

const RESOURCES: Option<&str> = option_env!("CUSTICON_DATADIR");
const DEVELOPMENT_RESOURCES: &str = "src/custicon";

pub fn resources() -> PathBuf {
    match RESOURCES {
        Some(installed) => PathBuf::from(installed),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(DEVELOPMENT_RESOURCES),
    }
}

pub fn development_data() -> Option<PathBuf> {
    match RESOURCES {
        Some(_) => None,
        None => Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data")),
    }
}
