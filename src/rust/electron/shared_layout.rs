//! CI-only shared-native-data candidate. The normal builder never calls this.
//!
//! The stock application and candidate contend on the same Electron lock, but
//! browser session data and the patched bundle identity remain separate.
//! The candidate retains the vendor-signed native executable and its stock
//! native identity. It does not copy, extract or reset credentials. Pin both
//! source fingerprints so a different vendor release is refused.

use std::path::Path;

use super::archive::sha256;

const PATHS: &str =
    "var paths = resolveAppPaths({ identifier: identity.identifier, resourceDir });";
const MKDIR: &str = "__hatsCopyFs.mkdirSync(paths.appData, { recursive: true, mode: 0o700 });";
const USER_DATA: &str = ".setPath(\"userData\", paths.appData);";
const SESSION_DATA: &str =
    "var electronDataDir = import_node_path15.default.join(paths.appData, \"electron\");";

fn replace_once(source: String, before: &str, after: &str) -> Result<String, String> {
    if source.matches(before).count() != 1 {
        return Err(format!("unrecognized shared layout anchor: {before}"));
    }
    Ok(source.replacen(before, after, 1))
}

pub(super) fn rewrite(main: &str, stock: &Path) -> Result<String, String> {
    if crate::devapp::plist_get(
        &stock.join("Contents/Info.plist"),
        "CFBundleShortVersionString",
    )
    .as_deref()
        != Some("0.105.0")
    {
        return Err("shared-data candidate supports only the pinned 0.105.0 layout".into());
    }
    let resources = stock.join("Contents/Resources");
    let asar = sha256(&std::fs::read(resources.join("app.asar")).map_err(|e| e.to_string())?)?;
    let native_path = resources.join("conductor-native-server");
    crate::sign::verify(&native_path)?;
    let native = sha256(&std::fs::read(native_path).map_err(|e| e.to_string())?)?;
    if asar != "4c77bdf80cf70cebcd5e2331fceb8e4672fdc13e4405bae28fa4fc09bb22208b"
        || native != "2966b389a4fc1e396da677082cf196cdd42008e724fe896fe25dd11269b2687e"
    {
        return Err("shared-data candidate requires the exact tested ARM64 release".into());
    }
    println!("Shared source fingerprints: ASAR={asar}, native={native}");
    let resources = serde_json::to_string(&resources).map_err(|e| e.to_string())?;
    let setup = r#"
const __hatsSharedFs = require("original-fs");
const __hatsSharedPath = require("node:path");
const __hatsSharedCrypto = require("node:crypto");
const __hatsStockResources = __STOCK_RESOURCES__;
const __hatsSharedHash = name => __hatsSharedCrypto.createHash("sha256").update(
  __hatsSharedFs.readFileSync(__hatsSharedPath.join(__hatsStockResources, name))
).digest("hex");
const __hatsPrivatePaths = resolveAppPaths({ identifier: identity.identifier, resourceDir });
var paths = resolveAppPaths({ identifier: "com.conductor.app", resourceDir });
function __hatsSharedExit(code, reason) {
  console.error("[hats-shared] " + reason);
  import_electron25.app.exit(code);
  process.exit(code);
}
let __hatsPreflightStage = "stock-asar";
try {
  if (__hatsSharedHash("app.asar") !== "__ASAR_HASH__") {
    __hatsSharedExit(1, "stock-asar-fingerprint-mismatch");
  }
  __hatsPreflightStage = "stock-native-server";
  if (__hatsSharedHash("conductor-native-server") !== "__NATIVE_HASH__") {
    __hatsSharedExit(1, "stock-native-fingerprint-mismatch");
  }
  __hatsPreflightStage = "candidate-native-server";
  const candidateNative = __hatsSharedPath.join(process.resourcesPath, "conductor-native-server");
  const candidateHash = __hatsSharedCrypto.createHash("sha256").update(
    __hatsSharedFs.readFileSync(candidateNative)
  ).digest("hex");
  if (candidateHash !== "__NATIVE_HASH__") {
    __hatsSharedExit(1, "candidate-native-fingerprint-mismatch");
  }
  __hatsPreflightStage = "stock-path-resolution";
  const expectedData = __hatsSharedPath.join(process.env.HOME, "Library/Application Support/com.conductor.app");
   if (paths.appData !== expectedData || paths.appData !== paths.appConfig) {
    __hatsSharedExit(1, "unexpected-stock-path-resolution");
  }
  __hatsPreflightStage = "stock-directory";
  const dataStat = __hatsSharedFs.lstatSync(paths.appData);
  if (!dataStat.isDirectory() || dataStat.isSymbolicLink()) {
    __hatsSharedExit(1, "unsafe-stock-directory");
  }
  __hatsPreflightStage = "stock-database";
  const dbStat = __hatsSharedFs.lstatSync(__hatsSharedPath.join(paths.appData, "conductor.db"));
  if (!dbStat.isFile() || dbStat.isSymbolicLink() || dbStat.nlink !== 1) {
    __hatsSharedExit(1, "unsafe-stock-database");
  }
  for (const suffix of ["-wal", "-shm", "-journal"]) {
    const journal = __hatsSharedPath.join(paths.appData, "conductor.db" + suffix);
    try {
      const stat = __hatsSharedFs.lstatSync(journal);
      if (!stat.isFile() || stat.isSymbolicLink() || stat.nlink !== 1) {
        __hatsSharedExit(1, "unsafe-stock-journal");
      }
    } catch (error) {
      if (error?.code !== "ENOENT") throw error;
    }
  }
  paths.appLog = __hatsPrivatePaths.appLog;
  console.info("[hats-shared] preflight-ok");
} catch (error) {
  __hatsSharedExit(1, "preflight-failed:" + __hatsPreflightStage + ":" + (error?.code || error?.name || "unknown"));
}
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
    /* Acquire once, using the vendor's exact app instance. The original startup
     * branch checks the result rather than attempting a second acquisition. */
    let main = replace_once(
        main,
        ".requestSingleInstanceLock()",
        ".hasSingleInstanceLock()",
    )?;
    let main = replace_once(
        main,
        USER_DATA,
        ".setPath(\"userData\", paths.appData);\nconsole.info(\"[hats-shared] acquiring-lock\");\nif (!import_electron25.app.requestSingleInstanceLock()) __hatsSharedExit(0, \"lock-rejected\");\nconsole.info(\"[hats-shared] lock-acquired\");",
    )?;
    let main = replace_once(
        main,
        "CONDUCTOR_APP_IDENTIFIER: identity.identifier,",
        "CONDUCTOR_APP_IDENTIFIER: \"com.conductor.app\", CONDUCTOR_HATS_SHARED_DATA: \"1\",",
    )?;
    replace_once(
        main,
        SESSION_DATA,
        "var electronDataDir = import_node_path15.default.join(__hatsPrivatePaths.appData, \"electron-shared\");",
    )
}
