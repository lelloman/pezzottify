# Tools for another app on the device

**Status**: Implemented (Android). Used by Ugo, the household assistant.

One trusted app on the same phone can find and play music in Pezzottify through
a bound service. There is no account to link and no token: Pezzottify acts as
whoever is signed in to it, and the server isn't involved in the connection.

## Who may call

`AppToolsService` is exported, and every call checks the caller: its package
name, alone in its UID, and its signing certificate must be the ones in the
build's configuration. Without them nobody may call (the default), nor can
anybody before Android 9.

```properties
# local.properties, or -PconnectionPropertiesFile
appTools.clientPackage=com.example.assistant
appTools.clientCertificate=<64 hex SHA-256 of its signing certificate>
```

The client should check Pezzottify's certificate too, before binding.

## The contract

Bind with the action `com.lelloman.pezzottify.APP_TOOLS` and Pezzottify's
package. The interface is
`android/app/src/main/aidl/.../apptools/IAppTools.aidl`; a client copies both
files as they are. Methods and their numbers never change; new ones go last.

- `tools()` answers `{"version": 1, "tools": [{"name", "description",
  "input_schema"}]}`. The list may grow: clients offer what it says.
- `run(callId, tool, input, callback)` takes a JSON object as `input`. The
  callback hears once, with `{"output": "..."}` or
  `{"error": "...", "code": "..."}`. Texts are English, for a model. Stay bound until then.

| Code | Meaning |
|---|---|
| `signed_out` | Nobody is signed in to Pezzottify |
| `not_started` | The music was loaded but wasn't heard within 20 seconds |
| `unknown_tool`, `bad_input` | The call was wrong |
| `failed` | The tool's own error |

## What it offers

The tools of the in-app assistant that search, browse, play and control the
queue (`AppTools.OFFERED`). Those that create, change or delete playlists are
left out until the calling app can ask the user first.

A call that starts music answers when a second of it has played, with what is
playing. A play tool given an album or track the catalog doesn't have
answers at once with `failed`, saying so, rather than waiting for music that
won't come. The assistant's own tools answer as soon as they have asked the player.

The service's declaration is in the shell's manifest, so it needs a new
Paravoid shell (see `android/PARAVOID.md`); the tools themselves can change in
a payload.
