# Zuchito Client - Cosmetics & Skin Sync Service

A tiny, free Cloudflare Worker + Workers KV service that lets Zuchito Client
players (offline/cracked and Microsoft accounts alike) share their active skin,
cape, equipped Poly+ cosmetics and particle color. Everything is keyed by the
lowercase username, with optional UUID aliases (including the deterministic
offline UUID).

## Deployed instance

This workspace is already deployed and live:

```
https://zuchito-cosmetic-sync.chhmeng3.workers.dev
```

- KV binding `PROFILES` = namespace `47f50f4f81cf4e4b8a0a586bd0b28874`
  (configured in `wrangler.toml`, account `chhmeng3@gmail.com`).
- Quick check: `curl https://zuchito-cosmetic-sync.chhmeng3.workers.dev/health`
  returns `{"ok":true,...}`.
- The Windows release build has this URL baked in as the build-time default
  (`ZUCHITO_COSMETIC_SYNC_URL` set while compiling `zuchito_polyplus`), so an
  installed Zuchito Client syncs out of the box without any extra setup.

## How Zuchito Client chooses the URL

Highest priority first:

1. `ZUCHITO_COSMETIC_SYNC_URL` environment variable.
2. `%APPDATA%\Zuchito\Zuchito Client\cosmetic_sync.json`:
   ```json
   { "url": "https://zuchito-cosmetic-sync.chhmeng3.workers.dev" }
   ```
   (or the equivalent `config_dir` when a custom data folder is used).
3. Build-time default from `ZUCHITO_COSMETIC_SYNC_URL` when compiling.
4. Otherwise sync is silently disabled and Wardrobe keeps working entirely
   from its local files; the local cache is always kept as a fallback.

## Re-deploying from scratch (fresh Cloudflare account)

```powershell
cd services/cosmetic-sync
npx wrangler login
npx wrangler kv namespace create PROFILES
# copy the printed "id" into wrangler.toml (replace REPLACE_WITH_KV_NAMESPACE_ID)
npx wrangler deploy
```

The deploy prints the only URL you need, for example
`https://zuchito-cosmetic-sync.<your-subdomain>.workers.dev`.

To build the client with that URL as the default for everyone, set the variable
before `cargo build --release`:
```powershell
$env:ZUCHITO_COSMETIC_SYNC_URL = "https://zuchito-cosmetic-sync.<your-subdomain>.workers.dev"
cargo build --release --bin zuchito_app
```

## API

| Method | Path | Description |
| --- | --- | --- |
| `GET` | `/health` | `{ "ok": true }` |
| `GET` | `/v1/player/:username` | Profile for a username (case-insensitive) |
| `PUT` | `/v1/player/:username` | Store a profile |
| `DELETE` | `/v1/player/:username` | Remove a profile |
| `GET` | `/v1/uuid/:uuid` | Profile by real or offline UUID |
| `GET/POST` | `/v1/players` | Batch fetch (`usernames`, `uuids`; max 100) |

Profile shape (camelCase):

```json
{
  "username": "Zuchito",
  "uuid": "39f3a489-5400-328c-bfc0-87ae0861e799",
  "offlineUuid": "39f3a489-5400-328c-bfc0-87ae0861e799",
  "skinBase64OrUrl": "data:image/png;base64,...",
  "slim": false,
  "skinHash": "40-char-sha1",
  "capeIdOrUrl": null,
  "cosmetics": [{ "slot": "cape", "cosmetic_id": 123 }, { "slot": "pet", "cosmetic_id": 45 }],
  "particleColor": 16711680,
  "updatedAt": 1766400000000
}
```

## Cost

The Cloudflare free plan covers this comfortably for friend groups: Workers
100,000 requests/day and KV 100,000 reads/day + 1,000 writes/day. Zuchito
Client only uploads when your look actually changes and refreshes remote
players on join plus a slow periodic tick, so writes stay low. The service is
open (no accounts); anyone with the URL can read/write profiles, which is the
trade-off for the simplest shared setup.
