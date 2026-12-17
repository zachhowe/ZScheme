# Toolchain management (`zsup`)

`zsup` installs ZScheme toolchains side by side and decides which one the `zs` and `zs-lsp` on your
PATH resolve to. It works the same way on Linux, macOS, and Windows.

## Installing

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/zachhowe/ZScheme/master/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/zachhowe/ZScheme/master/install.ps1 | iex
```

Both scripts download `zsup`, verify it against the release's `SHA256SUMS`, install the latest
toolchain, and put `~/.zscheme/bin` on your PATH. Pass `--no-modify-path` / `-NoModifyPath` to skip
the PATH change, and `--version <X.Y.Z>` (or `ZSCHEME_INSTALL_VERSION`) to install something other
than the latest release; a leading `v` is accepted there, matching the release tags. That is
deliberately not `ZSCHEME_VERSION`, which selects the installed toolchain `zs` runs and is commonly
exported to a name like `dev`.

Setting `ZSCHEME_HOME` installs somewhere other than `~/.zscheme`, and the scripts persist it as
well as PATH — through the generated `env`/`env.fish` on Unix, and the user environment on Windows.
Both are needed: `zs` finds its toolchains through `ZSCHEME_HOME`, never through its own location,
so a shim on PATH with the variable unset looks in an empty `~/.zscheme`. With `--no-modify-path` /
`-NoModifyPath` neither is set for you, and the closing message says what to set.

`zs` and `zs-lsp` are framework-dependent and need the [.NET 10 runtime](https://dotnet.microsoft.com/download).
`zsup` itself is a native binary with no such dependency, so it can tell you when the runtime is
missing. It warns rather than failing, so you can install the runtime afterwards.

## Commands

| Command | Purpose |
| --- | --- |
| `zsup install <version>` | Install a toolchain (`latest` resolves the newest release) |
| `zsup install <v> --from <archive\|dir>` | Install from a local archive or build directory |
| `zsup use <toolchain>` | Set the global default |
| `zsup use <toolchain> --local` | Pin the toolchain in `./.zscheme-version` |
| `zsup list [--verbose]` | List toolchains, marking the default and the active one |
| `zsup uninstall <toolchain> [--purge-cache]` | Remove a toolchain |
| `zsup link <name> <dir>` | Register a locally built tree as a toolchain |
| `zsup unlink <name>` | Remove a linked toolchain |
| `zsup which [zs\|zs-lsp]` | Print the resolved path (stdout) and where the choice came from (stderr) |
| `zsup self update` | Replace `zsup` with the latest release |
| `zsup self uninstall --yes` | Delete `~/.zscheme` |

`install` also takes `--force` (replace an existing installation, or a linked toolchain of the same
name) and `--no-default` (install without changing the default). Without `--force` it refuses both,
so a name never ends up with an installed directory and a link at once. The refusal happens as soon
as the version is known and before any asset is fetched, so `zsup install latest` on an up-to-date
installation costs one API call rather than a full release download.

A payload without both `zs` and `zs-lsp` is refused whatever the name: they ship together, and one
without the other installs cleanly and then fails from inside an editor, far from the install that
caused it. This is reachable in practice only through `--from`, pointed at a single project's build
output — see [Developing on the compiler itself](#developing-on-the-compiler-itself).

`--from` also refuses a source directory that contains the home. Installs stage under
`~/.zscheme/downloads/`, so `--from ~/.zscheme` — or `--from ~` — would have the copy writing into
its own source, which has no fixed point.

`link` refuses `~/.zscheme/bin`, and the home directory above it, because the `zs` there is the shim
itself: a toolchain pointing at it would make `zs` hand off to `zs` for as long as the machine held
out. The shim refuses the same handoff when it is asked to make it, and gives up after eight
handoffs in a row that never reach a compiler, so a link made by hand — or one pointing at a copy of
the bin directory somewhere else — ends in an error rather than a runaway.

## How a toolchain is selected

`~/.zscheme/bin/zs` and `zs-lsp` are the `zsup` binary under another name; it recognises how it was
invoked and hands off to the real executable. `zsup install` and `zsup self update` re-stamp both
names so they can never lag behind the `zsup` beside them. On Windows a name that is locked by a
process still running it cannot be replaced; the other names are stamped anyway, and each one that
was skipped is named in a warning telling you to close what is holding it and re-run the command
that stamped them — `zsup install <version> --force` after an install, or
`zsup self update <version>` after a self update, which names the version because a bare
`zsup self update` would find itself already current and stamp nothing. A skipped shim keeps
working — it is just the previous version.

Selection order, highest first:

1. **`ZSCHEME_VERSION`** — for one command or one shell.
2. **`.zscheme-version`** — the nearest one at or above the current directory, walking up to the
   filesystem root. One line holding a toolchain name; `#` comments and blank lines are skipped.
3. **The global default** — whatever `zsup use` last set, in `~/.zscheme/settings.json`.

```sh
echo 0.3.0 > .zscheme-version     # this project builds with 0.3.0
zsup use 0.4.0                    # everything else uses 0.4.0
ZSCHEME_VERSION=0.3.0 zs --version  # just this command
```

`zsup which` reports which rule applied, which is the quickest way to explain a surprising version.
It fails, printing nothing to stdout, when the selected toolchain does not actually hold the tool —
so `$(zsup which zs-lsp)` never hands an editor a path to a binary that is not there. Linking a
build output directory holding only `zs` is the usual way to reach that.

Note that `package.zspkg` is deliberately *not* a pin source. The manifest parser rejects unknown
fields, so a `(toolchain ...)` entry would make the manifest unreadable by every already-released
compiler — the opposite of what a pin is for.

## Layout

```
~/.zscheme/                        # override with ZSCHEME_HOME
├── bin/                           # the only directory that goes on PATH
│   ├── zsup                       # the real binary
│   ├── zs                         # hardlink (Unix) / copy (Windows) of zsup
│   └── zs-lsp
├── toolchains/
│   ├── 0.4.0/
│   │   ├── bin/                   # zs, zs-lsp and their assemblies
│   │   ├── packages/              # stdlib sources
│   │   ├── pkgcache/<version>/    # prebuilt packages, seeded on install
│   │   └── toolchain.json
│   └── dev.link                   # a linked toolchain: one line, an absolute path
├── settings.json                  # the global default
├── downloads/                      # transient download and staging space
├── env, env.fish                  # PATH (and ZSCHEME_HOME) snippets sourced by your profile (Unix)
└── cache/
    ├── pkg/<version>/             # compiled packages, keyed by compiler version
    ├── git/
    └── nuget/
```

The package cache being keyed by compiler version is what lets toolchains coexist: two versions
never share compiled packages, so installing one cannot corrupt another.

Installs are atomic. Everything is unpacked into `downloads/.staging-*` and committed with a single
directory rename, so an interrupted install leaves nothing half-written.

## The standard library

Each toolchain ships both the `packages/` sources and a prebuilt `pkgcache/`, which `zsup install`
copies into `cache/pkg/<version>/`. That makes the first compile instant and entirely offline —
building stdlib from source would otherwise need a NuGet restore and the .NET SDK.

Each entry is seeded the way the install itself is committed: assembled under a private `.seed-*`
name and renamed into place. An entry that exists is therefore an entry that is complete, which
matters because existence is the whole of what a later seed reads as "already cached" — there is no
marker file. `zsup install --force` reseeds, replacing an entry rather than merging into it.

The compiler writes to these caches the same way, under `.staging-*` (see
`ZScheme.Compiler.Cache.AtomicDirectory`): a package it auto-installs into `cache/pkg/`, and the
assemblies it extracts into `cache/nuget/`, both appear only once complete. Nothing serializes the
compiles that share a cache — `dotnet test` alone runs several test assemblies side by side — so
filling an entry in place let one process read a half-written one, miss on it, and redo the work
while the writer still held its files open. Scratch names are dot-prefixed and never a package
version, so a leftover from a killed process is skipped rather than seeded.

The prebuilt cache is stored as `pkgcache/<compiler version>/…`, and it is that version — not the
name the toolchain was installed under — that decides where it is seeded. The two differ whenever a
toolchain is installed under another name (`zsup install dev --from …`), and the compiler only ever
looks in `cache/pkg/<its own version>/`.

`ZSCHEME_CACHE_DIR` moves that directory, and seeding follows it: `zsup` resolves the destination
exactly the way a compile resolves its cache, so the two cannot end up pointing at different
directories. Seeding the home's copy for someone who has the variable exported would leave the first
compile building stdlib from source anyway, which is the whole thing this avoids.

The sources are still worth shipping: the cache rebuilds from them if it is ever cleared, and the
language server uses them for go-to-definition into stdlib.

A cached package assembly is not self-contained. It references the assemblies of the packages it
was built against rather than carrying a copy of their modules, so `pkgcache/<version>/` must be
seeded as a set — `zscheme-http.dll` alone is not loadable without `zscheme-stdlib.dll`. Its
`.metadata.json` names what it needs, and the compiler follows those entries when it loads one.
`publish.ps1` builds the whole set into a scratch cache before archiving it, so this holds for
what ships.

Because the key is the compiler version, one `cache/pkg/<version>/` can back several installed
toolchains. `zsup uninstall --purge-cache` therefore keeps it when any of the others still reports
that version, and says so. A linked toolchain is exempt from that half entirely — it has no entry in
the shared cache to remove, and its *name* is not a version, so `zsup link 0.4.0 ./build` must not be
read as a claim on `cache/pkg/0.4.0/`. Only its own `cache-dev/<name>/`, which is per-name and can
never be shared, is removed.

## Developing on the compiler itself

```sh
pwsh ./build-dev-toolchain.ps1 -Use
```

That builds both `zs` and `zs-lsp` into `dist/toolchain-dev/bin/`, links it as `dev`, and makes it
the default. `-Name` picks another name, `-Configuration Release` another configuration, and
`-NoLink` just builds the tree. Rerun it after a change: the link is a pointer, not a copy, so
nothing has to be reinstalled — though an editor has to restart the language server to pick up a
new `zs-lsp`, and on Windows a running one locks its own binary and has to be stopped before the
build can replace it.

Both projects, because **`zs` and `zs-lsp` always ship together**. They are separate projects with
separate output directories, so neither `bin/Debug/net10.0` is a toolchain by itself: linking the
CLI's gives a working `zs` and an editor that cannot start a language server, and linking the
language server's gives a tree with no `zs` in it at all. `zsup install` refuses a payload missing
either one, and `zsup link` warns about it — the tree may simply not have been built yet.

The dev tree lives inside the checkout on purpose. The compiler finds the standard library by
scanning up from its own location for a `packages/` directory, so `dist/toolchain-dev/bin/` resolves
to the repository's `packages/`: stdlib edits are live too, and nothing is copied.

A linked toolchain gets its own package cache at `~/.zscheme/cache-dev/<name>/`. Without that it
would report the same compiler version as the released toolchain and write to the same
`cache/pkg/<version>/`, so a work-in-progress metadata change could silently corrupt a working
installation. The trade-off is that a linked toolchain builds the standard library once on first
use.

## Building zsup itself

The release installers download a zsup binary; nothing else in the repository installs one built
from this checkout, and `build-dev-toolchain.ps1` expects to find zsup already on PATH. That is
what `install-zsup.ps1` is for — a bootstrap that does not go through a release:

```sh
pwsh ./install-zsup.ps1
```

It publishes the Native AOT binary for the machine it runs on (AOT cannot cross-compile; `-Rid`
overrides for a machine you can build on the same way), installs it as `$ZSCHEME_HOME/bin/zsup`
with the `zs` / `zs-lsp` shims beside it — hardlinks on Unix, copies on Windows, the same layout a
release install produces — and puts bin on PATH unless `-NoModifyPath`. It installs no toolchain:
`zsup list` right after is empty by design, and the usual next step is
`pwsh ./build-dev-toolchain.ps1 -Use`.

On a Homebrew Mac the native link needs OpenSSL and brotli, which macOS does not ship and Homebrew
keeps keg-only, so the script puts their `lib/` directories on `LIBRARY_PATH` (clang's `-L`
equivalent) for the build. Release runners need none of this.

## Editors

The language server on PATH is `zs-lsp`, which is the shim — so an editor follows whichever
toolchain is selected, including a per-project `.zscheme-version`, with no configuration. The
Zed extension resolves the server in this order:

1. `ZSCHEME_LSP_PATH`, if set.
2. The first `zs-lsp` on the worktree's PATH, handed to Zed as an absolute path. A bare name
   is not enough there: Zed spawns the server from the extension's work directory, and Windows
   looks for a bare name in that directory before it consults the PATH, so `zs-lsp` was never
   found even with `~/.zscheme/bin` on the PATH.
3. The shim itself — `$ZSCHEME_HOME/bin/zs-lsp`, or `~/.zscheme/bin/zs-lsp` (`zs-lsp.exe` on
   Windows) — so the extension works even when that directory is not on Zed's PATH. On
   Windows the home comes from `USERPROFILE`, not `HOME`, which Git Bash sets to a POSIX path.
4. The bare name `zs-lsp`, as a last resort.

`editor/zed/extension.wasm` is built with `cargo build --release --target wasm32-wasip2` in
`editor/zed/`, copying `target/wasm32-wasip2/release/zscheme_zed.wasm` over it.

Two settings bypass the shim by design, for pointing an editor at a specific build:

- `zscheme.languageServer.path` (VS Code)
- `ZSCHEME_LSP_PATH` (Zed)

## Environment variables

| Variable | Effect |
| --- | --- |
| `ZSCHEME_HOME` | Root for toolchains and caches (default `~/.zscheme`) |
| `ZSCHEME_VERSION` | Toolchain to use, outranking every other rule |
| `ZSCHEME_CACHE_DIR` | Package/git cache root; outranks `ZSCHEME_HOME` for those caches |
| `ZSCHEME_TOOLCHAIN` | Set *by* the shim for the child process; not an input |
| `ZSCHEME_GITHUB_REPO` | Repository releases are fetched from |
| `ZSCHEME_DIST_BASE_URL` | Base URL for downloads, for mirrors and offline testing |
| `ZSCHEME_GITHUB_API_URL` | API base URL `latest` is resolved from (default `https://api.github.com`) |
| `ZSCHEME_INSTALL_VERSION` | Version the bootstrap scripts install; read by them only, not by `zsup` |

A mirrored or airgapped setup needs both URL variables: `ZSCHEME_DIST_BASE_URL` covers asset
downloads, while resolving `latest` is an API call and follows `ZSCHEME_GITHUB_API_URL`. Naming an
explicit version avoids the API call entirely.

## Release assets

`zsup install` and both bootstrap scripts construct these names, so they must stay stable:

```
zscheme-<version>-<rid>.zip      # win-x64, win-arm64
zscheme-<version>-<rid>.tar.gz   # linux-x64, linux-arm64, osx-x64, osx-arm64
zsup-<version>-<rid>.zip|.tar.gz
SHA256SUMS                       # GNU coreutils format, covering every asset
```

Tags are bare versions (`0.4.0`, no `v` prefix), and `.github/workflows/release.yml` fails the build
if a tag disagrees with `Directory.Build.props`.

The `.tar.gz` archives are built on a Linux runner on purpose: tar entries written on Windows carry
mode 0644, which would leave a hand-extracted `zs` non-executable. `zsup` forces mode 0755 on
install regardless, but anyone unpacking a release by hand depends on the archive being right.
