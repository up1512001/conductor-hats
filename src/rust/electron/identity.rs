//! Isolate a packaged Electron copy before Electron or its native server uses paths.

pub const COPY_ID: &str = "com.conductor.app.hats";
pub const MARKER: &str = "__hatsElectronCopyIdentity";

/// Verify the explicit identity and update policy, not just an injection marker.
pub fn verify(main: &str) -> Result<(), String> {
    let expected = [
        "const __hatsElectronCopyIdentity = true;",
        "identity.identifier = \"com.conductor.app.hats\";",
        "identity.deepLinkScheme = \"conductor-dev\";",
        "identity.updaterEndpoint = \"https://updates.invalid/hats-copy\";",
    ];
    if expected.iter().any(|line| main.matches(line).count() != 1) {
        return Err("Electron identity or update policy does not match the supported copy".into());
    }
    Ok(())
}

pub fn rewrite(main: &str) -> Result<String, String> {
    let anchor = "var identity = resolveIdentity();";
    let paths_anchor =
        "var paths = resolveAppPaths({ identifier: identity.identifier, resourceDir });";
    if main.contains(MARKER)
        || main.matches(anchor).count() != 1
        || !main.contains("CONDUCTOR_APP_IDENTIFIER: identity.identifier")
        || main.matches(paths_anchor).count() != 1
    {
        return Err(
            "unrecognized Electron identity layout; refusing to create an unsafe copy".into(),
        );
    }
    let code = format!(
        "{anchor}\nconst {MARKER} = true;\nidentity.identifier = {COPY_ID:?};\nidentity.deepLinkScheme = \"conductor-dev\";\nidentity.updaterEndpoint = \"https://updates.invalid/hats-copy\";\n"
    );
    /* The settings cache is constructed before the native server creates its
     * directories. Initialize only this isolated copy's data directory. */
    let setup = format!(
        "{paths_anchor}\nconst __hatsCopyFs = require(\"node:fs\");\n__hatsCopyFs.mkdirSync(paths.appData, {{ recursive: true, mode: 0o700 }});\nif (__hatsCopyFs.lstatSync(paths.appData).isSymbolicLink()) throw new Error(\"Hats copy data directory must not be a symlink\");\n"
    );
    Ok(main
        .replacen(anchor, &code, 1)
        .replacen(paths_anchor, &setup, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_closed_on_unknown_and_duplicate_identity_layouts() {
        assert!(rewrite("var identity = resolveIdentity();").is_err());
        let source = "case \"com.conductor.app.hats\": CONDUCTOR_APP_IDENTIFIER: identity.identifier; var identity = resolveIdentity(); var paths = resolveAppPaths({ identifier: identity.identifier, resourceDir });";
        let patched = rewrite(source).unwrap();
        assert!(patched.contains("identity.identifier = \"com.conductor.app.hats\""));
        assert!(!patched.contains("identity.productName ="));
        assert!(patched.contains("__hatsCopyFs.mkdirSync(paths.appData"));
        assert!(patched.contains("isSymbolicLink()"));
        assert!(verify(&patched).is_ok());
        assert!(verify(
            &patched.replace("https://updates.invalid/hats-copy", "https://example.com")
        )
        .is_err());
        assert!(
            verify(&patched.replace("identity.identifier = \"com.conductor.app.hats\";", ""))
                .is_err()
        );
        assert!(rewrite(&patched).is_err());
        assert!(rewrite(&format!("{source}\n{source}")).is_err());
    }
}
