# Tools for another app on the device

**Status**: Implemented (Android). Used by Ugo, the household assistant, and by
PezzotTV on a TV, for its remote's assistant.

Trusted apps on the same device can find and play music in Pezzottify through
a bound service. There is no account to link and no token: Pezzottify acts as
whoever is signed in to it, and the server isn't involved in the connection.

## Who may call

`AppToolsService` is exported, and every call checks the caller: its package
name, alone in its UID, and its signing certificate must be among those in the
build's configuration. Without them nobody may call (the default), nor can
anybody before Android 9.

```properties
# local.properties, or -PconnectionPropertiesFile
appTools.clientPackage=com.example.assistant
appTools.clientCertificate=<64 hex SHA-256 of its signing certificate>
# more apps, or all of them
appTools.clients=com.example.tv=<64 hex>,com.example.other=<64 hex>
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

Finding music, every result named with its IDs:

- `search_catalog`: a few words, across the whole catalog.
- `find_music`: the playable library by any combination of track title words,
  album title words, artists in a role (composer, performer, conductor, any),
  release years and free text, as tracks or grouped by album. It is the
  server's `POST /v1/content/library/find`, which keeps the library in memory
  and refuses, with a reason, an artist it doesn't know in that role.
- `get_artist_discography`: an artist's playable albums and those they appear
  on, from the server.
- `search_works`, `get_work_recordings`: compositions, and every recording of
  one with its performers and album.

A call that starts music answers when a second of it has played, with what is
playing. A play tool given an album or track the catalog doesn't have
answers at once with `failed`, saying so, rather than waiting for music that
won't come. The assistant's own tools answer as soon as they have asked the player.

## Updates while used from outside

The shell starts a downloaded payload only at a cold start, and offers to
restart only while one of Pezzottify's screens shows. Used from another app,
with music in the background, the process can live for days. So once a payload
is staged, nothing has played for five minutes, no tool call came for five
minutes and no screen is open, Pezzottify stops its processes
(`IdleUpdateRestarter`, once per release); the next call starts the new one.

The service's declaration is in the shell's manifest, so it needs a new
Paravoid shell (see `android/PARAVOID.md`); the tools themselves can change in
a payload.
