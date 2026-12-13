//! Isolate a packaged Electron copy before Electron or its native server uses paths.

pub const COPY_ID: &str = "com.conductor.app.hats";
pub const MARKER: &str = "__hatsElectronCopyIdentity";

pub fn rewrite(main: &str) -> Result<String, String> {
    let anchor = "var identity = resolveIdentity();";
    if main.contains(MARKER)
        || main.matches(anchor).count() != 1
        || !main.contains("CONDUCTOR_APP_IDENTIFIER: identity.identifier")
        || !main.contains("identifier: identity.identifier, resourceDir")
    {
        return Err(
            "unrecognized Electron identity layout; refusing to create an unsafe copy".into(),
        );
    }
    let code = format!(
        "{anchor}\nconst {MARKER} = true;\nidentity.identifier = {COPY_ID:?};\nidentity.deepLinkScheme = \"conductor-dev\";\nidentity.updaterEndpoint = \"https://updates.invalid/hats-copy\";\n"
    );
    Ok(main.replacen(anchor, &code, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_closed_on_unknown_and_duplicate_identity_layouts() {
        assert!(rewrite("var identity = resolveIdentity();").is_err());
        let source = "case \"com.conductor.app.hats\": CONDUCTOR_APP_IDENTIFIER: identity.identifier; identifier: identity.identifier, resourceDir; var identity = resolveIdentity();";
        let patched = rewrite(source).unwrap();
        assert!(patched.contains("identity.identifier = \"com.conductor.app.hats\""));
        assert!(!patched.contains("identity.productName ="));
        assert!(rewrite(&patched).is_err());
        assert!(rewrite(&format!("{source}\n{source}")).is_err());
    }
}
