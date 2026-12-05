# hls-ij-proxy

IntelliJ's built-in LSP client doesn't tell haskell-language-server that `.hs` files are Haskell, so HLS ignores them and you get no errors or hover info. This proxy sits between the two and sets the `languageId` to `haskell` (or `cabal` for `.cabal` files) when a file is opened. Everything else passes through unchanged.

## Requirements

GHC, cabal and haskell-language-server, all from Homebrew:

```sh
brew install ghc cabal-install haskell-language-server
```

HLS only works with the GHC versions it was built for. Homebrew builds its HLS for its own GHC, so install both from Homebrew and upgrade them together.

You also need Rust to build the proxy (`brew install rust`) and an IntelliJ version that has Settings → Languages & Frameworks → Language Servers.

To check that HLS can load your project, run it from the project folder on your source folders, for example `haskell-language-server-wrapper src app test`. It should finish with `0 files failed`. Leave out the folder names and it also checks cabal's generated files in `dist-newstyle/`, which fail without anything being wrong.

## Usage

Build it and put the binary on your machine:

```sh
cargo build --release
cp target/release/hls-ij-proxy ~/.local/bin/
```

In IntelliJ, open Settings → Languages & Frameworks → Language Servers, add a server, and set:

- Executable path: the full path to `hls-ij-proxy`
- Arguments: `--lsp`
- File name patterns: `*.hs`, `*.lhs`, `*.cabal`, plus `hie.yaml` and `cabal.project.*` if you like

![IntelliJ Language Servers settings](docs/intellij-settings.png)

The proxy starts `haskell-language-server-wrapper` from your `PATH`. IntelliJ on macOS loads your login shell environment, so if the wrapper runs in your terminal, it will run here too.
