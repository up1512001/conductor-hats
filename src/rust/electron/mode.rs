//! Copy mode is recorded in the bundle, not a mutable preference.

use std::path::Path;

use super::{identity, is_app, native_keychain, open_checked, runner, shared_layout, MAIN};

pub const SHARED_META: &str = "<meta name=\"hats-data-mode\" content=\"shared\">";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DataMode {
    Isolated,
    Shared,
}

impl DataMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Isolated => "isolated",
            Self::Shared => "shared",
        }
    }
}

pub(super) fn from_main(main: &str) -> DataMode {
    if main.contains(shared_layout::MARKER) {
        DataMode::Shared
    } else {
        DataMode::Isolated
    }
}

pub(super) fn verify(app: &Path, main: &str) -> Result<DataMode, String> {
    identity::verify(main)?;
    if !main.contains(&format!(
        "const __hatsRunnerVersion = {:?};",
        runner::VERSION
    )) {
        return Err("old Electron runner guard; run hats repatch without --keep-app".into());
    }
    runner::verify(app)?;
    let mode = from_main(main);
    if mode == DataMode::Shared {
        shared_layout::verify_native(app, main)?;
    } else {
        native_keychain::verify(app)?;
    }
    Ok(mode)
}

pub fn current_mode(app: &Path) -> Result<DataMode, String> {
    if !is_app(app) || crate::devapp::bundle_id(app).as_deref() != Some(identity::COPY_ID) {
        return Ok(DataMode::Isolated);
    }
    let main = open_checked(app)?.text(MAIN)?;
    identity::verify(&main)?;
    Ok(from_main(&main))
}

pub fn select_mode(app: &Path, args: &[String]) -> Result<DataMode, String> {
    let shared = args.iter().any(|arg| arg == "--shared");
    let isolated = args.iter().any(|arg| arg == "--isolated");
    match (shared, isolated) {
        (true, true) => Err("choose either --shared or --isolated, not both".into()),
        (true, false) => Ok(DataMode::Shared),
        (false, true) => Ok(DataMode::Isolated),
        (false, false) => current_mode(app),
    }
}
