# Spotify Provider Setup

> **Note:** `sp` is an unofficial, personal project — not endorsed by or affiliated with Spotify. The Spotify backend is one provider implementation. You must bring your own Premium account and developer credentials.

The Spotify provider uses the [Spotify Web API](https://developer.spotify.com/documentation/web-api) for library access, search, and playback control, and [librespot](https://github.com/librespot-org/librespot) for audio playback. You need a Spotify Developer app to authenticate.

## Prerequisites

- A [Spotify Premium](https://www.spotify.com/premium/) account (required for playback via librespot)

## Create the app

1. Go to the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard)
2. Log in with your Spotify account
3. Click **Create app**
4. Fill in the form:
   - **App name:** anything you like (e.g., `sp`)
   - **App description:** anything (e.g., `Personal TUI client`)
   - **Redirect URI:** `http://127.0.0.1:8898/callback`
   - **Which API/SDKs are you planning to use?** Select **Web API**
5. Check the terms of service box and click **Save**

## Get your Client ID

1. From the dashboard, click on your new app
2. Click **Settings**
3. Copy the **Client ID** — you'll need this for `sp`

You do **not** need the Client Secret. `sp` uses the PKCE authorization flow, which doesn't require a secret.

## Configure sp

Add your Client ID to `$XDG_CONFIG_HOME/sp/config.toml` (typically `~/.config/sp/config.toml`):

```toml
[spotify]
client_id = "your-client-id-here"
```

## Authenticate

Run:

```bash
sp auth login
```

This opens your browser to authorize `sp` with your Spotify account. After you approve, the tokens are cached locally:

- `$XDG_DATA_HOME/sp/spotify/credentials.json` — librespot session credentials
- `$XDG_DATA_HOME/sp/spotify/refresh_token` — OAuth refresh token for the Web API

Future launches use cached credentials automatically. You only need to log in once.

## Scopes

`sp` requests these Spotify API scopes:

| Scope | Used for |
|-------|----------|
| `streaming` | Audio playback via librespot |
| `user-modify-playback-state` | Play, pause, skip, volume, shuffle, repeat |
| `user-read-playback-state` | Current track, devices, playback state |
| `user-read-currently-playing` | Now-playing display |
| `user-library-read` | Saved tracks and albums |
| `user-library-modify` | Save/unsave tracks and albums |
| `playlist-read-private` | Access private playlists |
| `playlist-read-collaborative` | Access collaborative playlists |

## Troubleshooting

### "Invalid redirect URI"

Make sure the redirect URI in your Spotify app settings is exactly:

```
http://127.0.0.1:8898/callback
```

No trailing slash, no `https`, no `localhost` — it must be `127.0.0.1`.

### "PREMIUM_REQUIRED" or playback fails

Librespot requires a Spotify Premium account. Free accounts can't stream audio through third-party clients.

### Token refresh fails

If authentication stops working after a long time, try logging in again:

```bash
sp auth logout
sp auth login
```

This clears cached credentials and starts a fresh authorization flow.
