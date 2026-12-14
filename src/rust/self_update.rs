//! Update the installed Hats CLI, not the vendor application or account state.

#[path = "update_install.rs"]
mod install;
#[path = "update_release.rs"]
mod release;

#[derive(Debug, Eq, PartialEq)]
struct Version {
    tag: String,
    core: [u64; 3],
    prerelease: bool,
}

impl Version {
    fn parse(raw: &str) -> Result<Self, String> {
        let value = raw.strip_prefix('v').unwrap_or(raw);
        let (core, pre) = value
            .split_once('-')
            .map_or((value, None), |(core, pre)| (core, Some(pre)));
        let number = |s: &str| {
            !s.is_empty()
                && s.bytes().all(|b| b.is_ascii_digit())
                && (s == "0" || !s.starts_with('0'))
        };
        let parts: Vec<_> = core.split('.').collect();
        if value.len() > 128
            || parts.len() != 3
            || !parts.iter().all(|s| number(s))
            || pre.is_some_and(|p| {
                !p.split('.').all(|s| {
                    !s.is_empty()
                        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                        && (!s.bytes().all(|b| b.is_ascii_digit()) || number(s))
                })
            })
        {
            return Err("expected a version such as v0.8.0-beta or 0.8.0".into());
        }
        let mut nums = [0; 3];
        for (dst, part) in nums.iter_mut().zip(parts) {
            *dst = part.parse().map_err(|_| "invalid version number")?;
        }
        Ok(Self {
            tag: format!("v{value}"),
            core: nums,
            prerelease: pre.is_some(),
        })
    }
}

#[derive(Debug, Eq, PartialEq)]
enum Request {
    Latest,
    Exact(Version),
}

fn request(args: &[String]) -> Result<Request, String> {
    match args {
        [] => Ok(Request::Latest),
        [flag, value] if flag == "--version" => Ok(Request::Exact(Version::parse(value)?)),
        [flag] if flag.starts_with("--version=") => {
            Ok(Request::Exact(Version::parse(&flag["--version=".len()..])?))
        }
        _ => Err("usage: hats update [--version VERSION]".into()),
    }
}

fn reject_downgrade(current: &Version, target: &Version, request: &Request) -> Result<(), String> {
    if *request == Request::Latest && target.core < current.core {
        return Err(format!(
            "latest stable {} is older than {}; explicitly select a version to downgrade",
            target.tag, current.tag
        ));
    }
    Ok(())
}

fn repository() -> Result<String, String> {
    let repo =
        std::env::var("CONDUCTOR_HATS_REPO").unwrap_or_else(|_| "up1512001/conductor-hats".into());
    let valid = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !repo
        .split_once('/')
        .is_some_and(|(owner, name)| valid(owner) && valid(name))
    {
        return Err("invalid CONDUCTOR_HATS_REPO; expected owner/repository".into());
    }
    Ok(repo)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let request = request(args)?;
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("Hats self-update supports Apple Silicon macOS only".into());
    }
    let targets = install::targets()?;
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let repo = repository()?;
    let target = release::resolve(&repo, &request)?;
    reject_downgrade(&current, &target, &request)?;
    let download = install::Scratch::new(&std::env::temp_dir())?;
    println!(
        "Checking release {} (installed {}).",
        target.tag, current.tag
    );
    let binary = release::download(&repo, &target, download.path())?;
    if install::replace(&binary, &targets, &target, &request)? {
        println!("Hats {} installed.", target.tag);
        println!("Accounts, routes, settings and Conductor were not changed.");
        println!(
            "Restart the mobile listener and repatch separately if your Conductor is supported."
        );
    } else {
        println!("Hats {} is already installed.", target.tag);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_latest_and_exact_versions() {
        assert_eq!(request(&[]).unwrap(), Request::Latest);
        let args = ["--version", "0.8.0-beta"].map(String::from);
        let exact = Request::Exact(Version::parse("v0.8.0-beta").unwrap());
        assert_eq!(request(&args).unwrap(), exact);
        assert_eq!(request(&["--version=v0.8.0-beta".into()]).unwrap(), exact);
    }

    #[test]
    fn rejects_unsafe_tags_and_invalid_arguments() {
        for version in [
            "",
            "latest",
            "../v1.2.3",
            "v01.2.3",
            "v1.2",
            "v1.2.3-01",
            "v1.2.3-",
        ] {
            assert!(Version::parse(version).is_err(), "{version}");
        }
        assert!(request(&["--version".into()]).is_err());
        assert!(request(&["--force".into()]).is_err());
    }

    #[test]
    fn default_channel_does_not_downgrade_a_beta() {
        let beta = Version::parse("0.8.0-beta").unwrap();
        let old = Version::parse("0.7.3").unwrap();
        let stable = Version::parse("0.8.0").unwrap();
        assert!(reject_downgrade(&beta, &old, &Request::Latest).is_err());
        assert!(reject_downgrade(&beta, &stable, &Request::Latest).is_ok());
        let exact = Request::Exact(Version::parse("0.7.3").unwrap());
        assert!(reject_downgrade(&beta, &old, &exact).is_ok());
    }
}
