# Hearth Live Messenger

A Windows Live Messenger–style desktop client for a self-hosted **Hearth** server.

Target runtime: **Windows 7 SP1, .NET Framework 4.8 (`net48`)**. No Electron, no Tauri, no WebView2,
no .NET 5+. The look is rebuilt from the real Windows Live Messenger chrome, not approximated.

Private local project. Not published, not redistributed.

---

## Status

| Area | State |
|---|---|
| Protocol layer (`Core`) | complete: auth, remember-device, contacts, rooms, messages, attachments, search, media, presence, reconnect + backfill |
| Unit tests | 72 passing (`tools\test.ps1`) |
| Live smoke | green against a real server (`tools\live-smoke`) |

See docs/SCOPE.md (not included) for the full scope, evidence trail, risks and roadmap.

## Layout

```
src/HearthLiveMessenger.Core/     HTTP + WebSocket client, DTOs, transcript store
src/HearthLiveMessenger.App/      WPF application (net48)
tests/HearthLiveMessenger.Tests/  unit tests
tools/live-smoke/                 read-only acceptance run against a live server
tools/extract-wlm-assets.ps1      reproducible asset extraction (needs a WLM install)
docs/SCOPE.md                     scope of work
```

## Build

```powershell
dotnet build HearthLiveMessenger.sln
```

The .NET 4.8 targeting pack is not installed on every machine; the build supplies it through
`Microsoft.NETFramework.ReferenceAssemblies` (see `Directory.Build.props`).

## Test

```powershell
powershell -ExecutionPolicy Bypass -File tools\test.ps1
```

Use this rather than a bare `dotnet test`: the workspace may live on an SMB share, where .NET
refuses to load assemblies from the network path (`HRESULT 0x80131515`). The script compiles in
place and redirects test output to `%TEMP%`.

## Live smoke

Credentials are read from the environment and are never stored in the repository:

```powershell
$env:HEARTH_URL  = "https://call.cdsrv.com"
$env:HEARTH_USER = "..."
$env:HEARTH_PASS = "..."
dotnet run --project tools\live-smoke
```

It never posts messages, deletes anything, or changes the profile. `HEARTH_SMOKE_WRITE=1` adds a
reversible remember-device check (mint → rotate → forget).

## Notes for Windows 7 SP1

- TLS 1.2 is forced in a static constructor; Windows 7 SP1 does not negotiate it by default.
- `ClientWebSocket` ships in `System.dll` on `net48`. Do **not** add `System.Net.WebSockets.Client`
  4.3.0 — it injects a `System.Net.Http` facade that breaks the build.
- `User-Agent` is a restricted header on `ClientWebSocket` for `net48`; only `Cookie` may be set on
  the upgrade request.

