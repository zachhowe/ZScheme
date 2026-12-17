use zed_extension_api::{self as zed, Result};

struct ZSchemeExtension;

impl zed::Extension for ZSchemeExtension {
    fn new() -> Self {
        ZSchemeExtension
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let env = worktree.shell_env();
        let lookup = |name: &str| {
            env.iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.to_string())
        };

        // Extra arguments, whitespace separated — e.g. ZSCHEME_LSP_ARGS="--debug" turns on
        // the server's verbose logging, which Zed captures into its own log.
        let args = lookup("ZSCHEME_LSP_ARGS")
            .map(|raw| raw.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();

        Ok(zed::Command {
            command: server_command(lookup("ZSCHEME_LSP_PATH").as_deref(), &env, &|name| {
                worktree.which(name)
            }),
            args,
            env: Default::default(),
        })
    }
}

/// Picks the `zs-lsp` to launch, in order of preference:
///
/// 1. `ZSCHEME_LSP_PATH`, used exactly as given — an explicit override.
/// 2. The first `zs-lsp` on the worktree's `PATH`, resolved to an absolute path. A bare
///    command name is not enough: Zed spawns the server with the extension's work directory
///    as its cwd, and Windows resolves a bare name against that directory before it consults
///    the `PATH` — so `zs-lsp` became `<work>/zscheme/zs-lsp` and failed with "The system
///    cannot find the file specified" even with `~/.zscheme/bin` on the `PATH`.
/// 3. zsup's shim, `<home>/bin/zs-lsp(.exe)`, for `<home>` = `$ZSCHEME_HOME`, else
///    `~/.zscheme`. The shim is the zsup binary under another name and hands off to the
///    current toolchain — the global default, or a `.zscheme-version` pin above the project —
///    so this follows whichever toolchain `zsup` has set, without `~/.zscheme/bin` having to
///    be on Zed's `PATH`. The home is resolved the way `ZSchemeHome.GetHome` resolves it:
///    `ZSCHEME_HOME`, else the user profile. On Windows that is `USERPROFILE`; `HOME` is
///    deliberately not consulted there, because a POSIX-style `HOME` from Git Bash or MSYS
///    (`/c/Users/...`) is not a path Zed can spawn.
/// 4. The bare name `zs-lsp`, as before, so the failure mode with nothing installed is
///    unchanged.
fn server_command(
    override_path: Option<&str>,
    env: &[(String, String)],
    which: &dyn Fn(&str) -> Option<String>,
) -> String {
    if let Some(path) = override_path.map(str::trim).filter(|p| !p.is_empty()) {
        return path.to_string();
    }

    // Some hosts match the name exactly, so the Windows spelling gets its own ask.
    if let Some(path) = which("zs-lsp").or_else(|| which("zs-lsp.exe")) {
        return path;
    }

    zsup_shim(env).unwrap_or_else(|| "zs-lsp".to_string())
}

/// The `zs-lsp` shim in zsup's bin directory, when the home can be resolved from the
/// environment — see [`server_command`], rule 3.
fn zsup_shim(env: &[(String, String)]) -> Option<String> {
    let windows = env_get(env, "USERPROFILE").is_some();
    let (root, is_root) = match env_get(env, "ZSCHEME_HOME") {
        Some(home) => (home, true),
        None => (
            env_get(env, if windows { "USERPROFILE" } else { "HOME" })?,
            false,
        ),
    };
    // ZSCHEME_HOME is the .zscheme root itself; the user profile is not.
    let root = if is_root {
        root.to_string()
    } else {
        join(root, ".zscheme", windows)
    };
    let bin = join(&root, "bin", windows);
    Some(join(
        &bin,
        if windows { "zs-lsp.exe" } else { "zs-lsp" },
        windows,
    ))
}

/// The value of `name` in `env`, treating a blank value as unset — the way zsup's own home
/// resolution does.
fn env_get<'a>(env: &'a [(String, String)], name: &str) -> Option<&'a str> {
    env.iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.trim().is_empty())
}

/// Joins two path components with the platform's separator, tolerating a trailing separator
/// on the base. The extension is one wasm binary for every platform, so the separator is
/// chosen from the environment rather than `cfg!`.
fn join(base: &str, component: &str, windows: bool) -> String {
    let base = base.trim_end_matches(['\\', '/']);
    let separator = if windows { '\\' } else { '/' };
    format!("{base}{separator}{component}")
}

zed::register_extension!(ZSchemeExtension);

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn no_which(_: &str) -> Option<String> {
        None
    }

    const WINDOWS_USER: &[(&str, &str)] = &[
        ("USERPROFILE", r"C:\Users\me"),
        ("HOME", "/c/Users/me"), // Git Bash / MSYS
    ];

    #[test]
    fn override_path_wins() {
        let env = env_of(WINDOWS_USER);
        let command = server_command(Some("/opt/dev/zs-lsp"), &env, &no_which);
        assert_eq!(command, "/opt/dev/zs-lsp");
    }

    #[test]
    fn blank_override_is_ignored() {
        let env = env_of(WINDOWS_USER);
        let command = server_command(Some("   "), &env, &no_which);
        assert_eq!(command, r"C:\Users\me\.zscheme\bin\zs-lsp.exe");
    }

    #[test]
    fn path_hit_beats_the_zsup_shim() {
        let env = env_of(&[("HOME", "/home/me")]);
        let command = server_command(None, &env, &|name| {
            (name == "zs-lsp").then(|| "/usr/local/bin/zs-lsp".to_string())
        });
        assert_eq!(command, "/usr/local/bin/zs-lsp");
    }

    #[test]
    fn path_lookup_tries_the_windows_spelling() {
        let env = env_of(WINDOWS_USER);
        let command = server_command(None, &env, &|name| {
            (name == "zs-lsp.exe").then(|| r"C:\tools\zs-lsp.exe".to_string())
        });
        assert_eq!(command, r"C:\tools\zs-lsp.exe");
    }

    #[test]
    fn windows_uses_the_user_profile_and_the_exe_spelling() {
        // HOME is a POSIX path here; it must lose to USERPROFILE.
        let env = env_of(WINDOWS_USER);
        assert_eq!(
            server_command(None, &env, &no_which),
            r"C:\Users\me\.zscheme\bin\zs-lsp.exe"
        );
    }

    #[test]
    fn user_profile_is_what_marks_windows() {
        // Without USERPROFILE there is no Windows signal, so HOME is taken at face value as a
        // POSIX home — which is why the Git Bash case above has to key off USERPROFILE.
        let env = env_of(&[("HOME", "/c/Users/me")]);
        assert_eq!(
            server_command(None, &env, &no_which),
            "/c/Users/me/.zscheme/bin/zs-lsp"
        );
    }

    #[test]
    fn unix_uses_home() {
        let env = env_of(&[("HOME", "/home/me")]);
        assert_eq!(
            server_command(None, &env, &no_which),
            "/home/me/.zscheme/bin/zs-lsp"
        );
    }

    #[test]
    fn zscheme_home_is_the_root_already() {
        let env = env_of(&[("USERPROFILE", r"C:\Users\me"), ("ZSCHEME_HOME", r"D:\zs\")]);
        assert_eq!(
            server_command(None, &env, &no_which),
            r"D:\zs\bin\zs-lsp.exe"
        );

        let env = env_of(&[("HOME", "/home/me"), ("ZSCHEME_HOME", "/opt/zs/")]);
        assert_eq!(server_command(None, &env, &no_which), "/opt/zs/bin/zs-lsp");
    }

    #[test]
    fn blank_zscheme_home_counts_as_unset() {
        let env = env_of(&[("HOME", "/home/me"), ("ZSCHEME_HOME", "  ")]);
        assert_eq!(
            server_command(None, &env, &no_which),
            "/home/me/.zscheme/bin/zs-lsp"
        );
    }

    #[test]
    fn unix_without_home_falls_back_to_the_bare_name() {
        assert_eq!(server_command(None, &[], &no_which), "zs-lsp");
    }
}
