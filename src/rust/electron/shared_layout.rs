//! CI-only shared-native-data candidate. The normal builder never calls this.
//!
//! The stock application and candidate contend on the same Electron lock, but
//! browser session data and the patched bundle identity remain separate. Pin
//! the original archive and native server so an update cannot silently change
//! the lock protocol or database schema.

use std::path::Path;

use super::archive::sha256;

const PATHS: &str = "var paths = resolveAppPaths({ identifier: identity.identifier, resourceDir });";
const MKDIR: &str = "__hatsCopyFs.mkdirSync(paths.appData, { recursive: true, mode: 0o700 });";
const USER_DATA: &str = ".setPath(\"userData\", paths.appData);";
const SESSION_DATA: &str = "var electronDataDir = import_node_path15.default.join(paths.appData, \"electron\");";

fn replace_once(source: String, before: &str, after: &str) -> Result<String, String> {
    if source.matches(before).count() != 1 {
        return Err(format!("unrecognized shared layout anchor: {before}"));
    }
    Ok(source.replacen(before, after, 1))
}

pub(super) fn rewrite(main: &str, stock: &Path) -> Result<String, String> {
    if crate::devapp::plist_get(&stock.join("Contents/Info.plist"), "CFBundleShortVersionString")
        .as_deref() != Some("0.105.0")
    {
        return Err("shared-data candidate supports only the pinned 0.105.0 layout".into());
    }
    let resources = stock.join("Contents/Resources");
    let asar = sha256(&std::fs::read(resources.join("app.asar")).map_err(|e| e.to_string())?)?;
    let native = sha256(&std::fs::read(resources.join("conductor-native-server")).map_err(|e| e.to_string())?)?;
    println!("Shared source fingerprints: ASAR={asar}, native={native}");
    let resources = serde_json::to_string(&resources).map_err(|e| e.to_string())?;
    let setup = r#"
const __hatsSharedFs = require("node:fs");
const __hatsSharedPath = require("node:path");
const __hatsSharedCrypto = require("node:crypto");
const __hatsStockResources = __STOCK_RESOURCES__;
const __hatsSharedHash = name => __hatsSharedCrypto.createHash("sha256").update(
  __hatsSharedFs.readFileSync(__hatsSharedPath.join(__hatsStockResources, name))
).digest("hex");
if (__hatsSharedHash("app.asar") !== "__ASAR_HASH__" ||
    __hatsSharedHash("conductor-native-server") !== "__NATIVE_HASH__") {
  throw new Error("Stock Conductor changed; rebuild the shared copy before launching");
}
const __hatsPrivatePaths = resolveAppPaths({ identifier: identity.identifier, resourceDir });
var paths = resolveAppPaths({ identifier: "com.conductor.app", resourceDir });
if (paths.appData !== paths.appConfig ||
    !__hatsSharedFs.lstatSync(paths.appData).isDirectory() ||
    __hatsSharedFs.lstatSync(paths.appData).isSymbolicLink()) {
  throw new Error("Stock data directory is missing or not a real directory");
}
paths.appLog = __hatsPrivatePaths.appLog;
"#;
    let setup = setup
        .replace("__STOCK_RESOURCES__", &resources)
        .replace("__ASAR_HASH__", &asar)
        .replace("__NATIVE_HASH__", &native);
    let main = replace_once(main.to_string(), PATHS, &setup)?;
    let main = replace_once(
        main,
        MKDIR,
        "__hatsCopyFs.mkdirSync(__hatsPrivatePaths.appData, { recursive: true, mode: 0o700 });",
    )?;
    let main = replace_once(
        main,
        USER_DATA,
        ".setPath(\"userData\", paths.appData);\nif (!require(\"electron\").app.requestSingleInstanceLock()) process.exit(0);",
    )?;
    replace_once(
        main,
        SESSION_DATA,
        "var electronDataDir = import_node_path15.default.join(__hatsPrivatePaths.appData, \"electron\");",
    )
}
