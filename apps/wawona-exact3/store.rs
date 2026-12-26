// Wawona macOS native store backed by wawona-data (machines.json persistence).
// Used when host.macos.store = true and host.macos.storePackage = "wawona-data".
use exact_data_seam::DataSource;
use exact_engine_api::{CallFailure, CallFailureKind, Reply};
use exact_plan::Value;
use std::path::PathBuf;
use wawona_data::Wawona;

pub struct Store {
    source: Wawona,
}

impl Store {
    pub fn open(_dir: PathBuf) -> Result<Self, String> {
        Ok(Self {
            source: Wawona::default(),
        })
    }

    pub fn call(&mut self, source: &str, args: &[u8]) -> Reply {
        let bad = |kind, msg: &str| Reply::Called(Err(CallFailure::new(kind, msg)));
        let Ok(Value::List(values)) = Value::from_bytes(args) else {
            return bad(CallFailureKind::BadArguments, "Expected a list of arguments.");
        };
        match self.source.query(source, values.as_ref()) {
            Ok(value) => Reply::Called(Ok(value.to_bytes())),
            Err(err) => bad(CallFailureKind::Unavailable, &err.to_string()),
        }
    }
}
