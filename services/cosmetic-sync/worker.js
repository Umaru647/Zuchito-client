// Zuchito Client - shared Cosmetics & Skin Sync service (Cloudflare Worker + KV).
//
// One Worker URL is all a Zuchito Client install needs. Profiles are stored
// under the lowercase username and optionally indexed by UUID (including the
// deterministic offline UUID) so the in-game client can look players up by
// either identity.

const MAX_BODY_BYTES = 256 * 1024;
const MAX_BATCH = 100;
const MAX_SKIN_CHARS = 200 * 1024;
const MAX_COSMETICS = 64;
const USERNAME_RE = /^[A-Za-z0-9_]{1,32}$/;
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, PUT, POST, DELETE, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type, Authorization",
  "Access-Control-Max-Age": "86400",
};

function json(data, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
      ...CORS_HEADERS,
    },
  });
}

function error(status, message) {
  return json({ error: message }, status);
}

function playerKey(username) {
  return `player:${username.toLowerCase()}`;
}

function uuidKey(uuid) {
  return `uuid:${String(uuid).toLowerCase()}`;
}

function cleanUsername(raw) {
  let value;
  try {
    value = decodeURIComponent(String(raw ?? "")).trim();
  } catch {
    value = "";
  }
  if (!USERNAME_RE.test(value)) return null;
  return value;
}

function cleanUuid(raw) {
  if (typeof raw !== "string") return null;
  const value = raw.trim().toLowerCase();
  return UUID_RE.test(value) ? value : null;
}

function normalizeProfile(body, pathUsername) {
  if (!body || typeof body !== "object" || Array.isArray(body)) return null;

  const displayUsername =
    typeof body.username === "string" && body.username.trim()
      ? body.username.trim()
      : pathUsername;
  const username = cleanUsername(displayUsername) || cleanUsername(pathUsername);
  if (!username) return null;

  const profile = {
    username,
    updatedAt:
      typeof body.updatedAt === "number" && Number.isFinite(body.updatedAt)
        ? Math.trunc(body.updatedAt)
        : Date.now(),
  };

  const uuid = cleanUuid(body.uuid);
  if (uuid) profile.uuid = uuid;
  const offlineUuid = cleanUuid(body.offlineUuid ?? body.offline_uuid);
  if (offlineUuid) profile.offlineUuid = offlineUuid;

  const skin = body.skinBase64OrUrl ?? body.skin_base64_or_url;
  if (typeof skin === "string" && skin.length > 0 && skin.length <= MAX_SKIN_CHARS) {
    profile.skinBase64OrUrl = skin;
  } else {
    profile.skinBase64OrUrl = null;
  }

  if (typeof body.slim === "boolean") profile.slim = body.slim;
  const skinHash = body.skinHash ?? body.skin_hash;
  if (typeof skinHash === "string" && /^[0-9a-fA-F]{32,64}$/.test(skinHash)) {
    profile.skinHash = skinHash.toLowerCase();
  }

  const cape = body.capeIdOrUrl ?? body.cape_id_or_url;
  if (typeof cape === "string" && cape.length > 0) {
    profile.capeIdOrUrl = cape.slice(0, 4096);
  } else if (typeof cape === "number" && Number.isFinite(cape)) {
    profile.capeIdOrUrl = String(Math.trunc(cape));
  } else {
    profile.capeIdOrUrl = null;
  }

  const cosmetics = Array.isArray(body.cosmetics) ? body.cosmetics : [];
  profile.cosmetics = [];
  for (const item of cosmetics.slice(0, MAX_COSMETICS)) {
    if (!item || typeof item !== "object") continue;
    const slot = String(item.slot ?? "").trim().toLowerCase();
    const rawId = item.cosmetic_id ?? item.cosmeticId ?? item.id;
    const id = typeof rawId === "number" ? rawId : Number(rawId);
    if (!slot || !Number.isFinite(id)) continue;
    profile.cosmetics.push({ slot, cosmetic_id: Math.trunc(id) });
  }

  const particle = body.particleColor ?? body.particle_color;
  if (particle === null || particle === undefined) {
    profile.particleColor = null;
  } else {
    const value = Number(particle);
    profile.particleColor = Number.isFinite(value) ? Math.trunc(value) : null;
  }

  const raw = JSON.stringify(profile);
  if (raw.length > MAX_BODY_BYTES) return null;
  return profile;
}

async function readProfile(env, username) {
  const raw = await env.PROFILES.get(playerKey(username));
  if (!raw) return null;
  try {
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

async function resolveUuid(env, uuid) {
  const username = await env.PROFILES.get(uuidKey(uuid));
  if (!username) return null;
  return readProfile(env, username);
}

async function handlePut(env, username, request) {
  let body;
  try {
    body = await request.json();
  } catch {
    return error(400, "invalid JSON body");
  }
  const profile = normalizeProfile(body, username);
  if (!profile) return error(400, "invalid profile payload");

  const lower = profile.username.toLowerCase();
  const previousRaw = await env.PROFILES.get(playerKey(lower));
  await env.PROFILES.put(playerKey(lower), JSON.stringify(profile));

  // Refresh the UUID aliases (and remove aliases the profile no longer uses).
  let previous = null;
  try {
    previous = previousRaw ? JSON.parse(previousRaw) : null;
  } catch {
    previous = null;
  }
  const oldAliases = new Set();
  if (previous) {
    for (const alias of [previous.uuid, previous.offlineUuid]) {
      const cleaned = cleanUuid(alias);
      if (cleaned) oldAliases.add(cleaned);
    }
  }
  const newAliases = new Set();
  for (const alias of [profile.uuid, profile.offlineUuid]) {
    if (alias) newAliases.add(alias);
  }
  for (const alias of oldAliases) {
    if (!newAliases.has(alias)) {
      const owner = await env.PROFILES.get(uuidKey(alias));
      if (owner === lower) await env.PROFILES.delete(uuidKey(alias));
    }
  }
  for (const alias of newAliases) {
    await env.PROFILES.put(uuidKey(alias), lower);
  }

  return json({ ok: true, profile });
}

async function handleDelete(env, username) {
  const lower = username.toLowerCase();
  const previous = await readProfile(env, lower);
  if (previous) {
    for (const alias of [previous.uuid, previous.offlineUuid]) {
      const cleaned = cleanUuid(alias);
      if (cleaned) {
        const owner = await env.PROFILES.get(uuidKey(cleaned));
        if (owner === lower) await env.PROFILES.delete(uuidKey(cleaned));
      }
    }
  }
  await env.PROFILES.delete(playerKey(lower));
  return json({ ok: true });
}

async function readBatch(env, usernames, uuids) {
  const profiles = new Map();
  const tasks = [];
  for (const raw of usernames) {
    const username = cleanUsername(raw);
    if (!username) continue;
    tasks.push(
      readProfile(env, username).then((profile) => {
        if (profile) profiles.set(username.toLowerCase(), profile);
      }),
    );
  }
  for (const raw of uuids) {
    const uuid = cleanUuid(raw);
    if (!uuid) continue;
    tasks.push(
      resolveUuid(env, uuid).then((profile) => {
        if (profile) profiles.set(profile.username.toLowerCase(), profile);
      }),
    );
  }
  await Promise.all(tasks);
  return [...profiles.values()];
}

async function handleBatch(env, request) {
  let usernames = [];
  let uuids = [];
  const url = new URL(request.url);
  if (request.method === "GET") {
    usernames = (url.searchParams.get("usernames") || "").split(",").filter(Boolean);
    uuids = (url.searchParams.get("uuids") || "").split(",").filter(Boolean);
  } else {
    let body;
    try {
      body = await request.json();
    } catch {
      return error(400, "invalid JSON body");
    }
    if (Array.isArray(body?.usernames)) usernames = body.usernames;
    if (Array.isArray(body?.uuids)) uuids = body.uuids;
  }
  if (usernames.length + uuids.length > MAX_BATCH) {
    return error(400, `at most ${MAX_BATCH} identities per request`);
  }
  return json({ profiles: await readBatch(env, usernames.slice(0, MAX_BATCH), uuids.slice(0, MAX_BATCH)) });
}

export default {
  async fetch(request, env) {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }
    if (!env?.PROFILES) {
      return error(500, "KV binding PROFILES is not configured");
    }

    try {
      const url = new URL(request.url);
      const path = url.pathname.replace(/\/+$/, "") || "/";

      if (request.method === "GET" && (path === "/" || path === "/health")) {
        return json({
          ok: true,
          service: "zuchito-cosmetic-sync",
          endpoints: [
            "GET/PUT/DELETE /v1/player/:username",
            "GET /v1/uuid/:uuid",
            "GET/POST /v1/players",
          ],
        });
      }

      const playerMatch = path.match(/^\/v1\/player\/([^/]+)$/);
      if (playerMatch) {
        const username = cleanUsername(playerMatch[1]);
        if (!username) return error(400, "invalid username");
        if (request.method === "GET") {
          const profile = await readProfile(env, username);
          return profile ? json(profile) : error(404, "not_found");
        }
        if (request.method === "PUT") return handlePut(env, username, request);
        if (request.method === "DELETE") return handleDelete(env, username);
        return error(405, "method not allowed");
      }

      const uuidMatch = path.match(/^\/v1\/uuid\/([^/]+)$/);
      if (uuidMatch) {
        if (request.method !== "GET") return error(405, "method not allowed");
        const uuid = cleanUuid(uuidMatch[1]);
        if (!uuid) return error(400, "invalid uuid");
        const profile = await resolveUuid(env, uuid);
        return profile ? json(profile) : error(404, "not_found");
      }

      if (path === "/v1/players") {
        if (request.method !== "GET" && request.method !== "POST") {
          return error(405, "method not allowed");
        }
        return handleBatch(env, request);
      }

      return error(404, "not_found");
    } catch (err) {
      return error(500, `sync service error: ${err?.message ?? err}`);
    }
  },
};
