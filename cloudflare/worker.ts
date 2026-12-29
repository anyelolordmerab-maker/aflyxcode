export interface Env {
  AFLYX_ORIGIN: string;
  AFLYX_EDGE_TOKEN: string;
  // Client authentication. At least one method must be configured; when both
  // are configured, both must pass (defense in depth).
  AFLYX_CLIENT_TOKEN?: string;
  AFLYX_ACCESS_TEAM_DOMAIN?: string;
  AFLYX_ACCESS_AUD?: string;
  ASSETS: Fetcher;
}

const JWKS_TTL_MS = 60 * 60 * 1000;
// Do not refetch the JWKS for an unknown kid more often than this: an attacker
// could otherwise force one origin fetch per request with random kids.
const JWKS_MIN_REFETCH_MS = 60 * 1000;
const CLOCK_SKEW_SECONDS = 60;

interface JwksCache {
  fetchedAt: number;
  keys: Map<string, CryptoKey>;
}

let jwksCache: JwksCache | null = null;

function unauthorized(): Response {
  return new Response("Unauthorized", {
    status: 401,
    headers: {
      "WWW-Authenticate": "Bearer",
      "Content-Type": "text/plain; charset=utf-8",
    },
  });
}

function misconfigured(detail: string): Response {
  return new Response(`Gateway misconfigured: ${detail}`, {
    status: 500,
    headers: { "Content-Type": "text/plain; charset=utf-8" },
  });
}

function decodeBase64Url(value: string): Uint8Array {
  const normalized = value.replace(/-/g, "+").replace(/_/g, "/");
  const padded = normalized + "=".repeat((4 - (normalized.length % 4)) % 4);
  const binary = atob(padded);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function decodeJsonPart(value: string): Record<string, unknown> {
  const text = new TextDecoder().decode(decodeBase64Url(value));
  return JSON.parse(text) as Record<string, unknown>;
}

async function sha256(value: string): Promise<Uint8Array> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
  return new Uint8Array(digest);
}

// Hash both values first so the comparison runs over fixed-length digests and
// leaks neither the length nor a matching prefix of the secret.
async function constantTimeEqual(a: string, b: string): Promise<boolean> {
  const [digestA, digestB] = await Promise.all([sha256(a), sha256(b)]);
  let diff = digestA.length ^ digestB.length;
  for (let i = 0; i < digestA.length; i++) diff |= digestA[i] ^ digestB[i];
  return diff === 0;
}

function normalizeTeamDomain(raw: string): string | null {
  const trimmed = raw.trim().replace(/\/+$/, "");
  if (!trimmed) return null;
  const withScheme = /^https:\/\//i.test(trimmed)
    ? trimmed
    : `https://${trimmed.replace(/^http:\/\//i, "")}`;
  try {
    const url = new URL(withScheme);
    if (url.protocol !== "https:" || url.username || url.password) return null;
    return url.origin;
  } catch {
    return null;
  }
}

async function loadAccessKey(teamDomain: string, kid: string, force: boolean): Promise<CryptoKey | null> {
  if (jwksCache) {
    const fresh = Date.now() - jwksCache.fetchedAt < JWKS_TTL_MS;
    const cached = jwksCache.keys.get(kid);
    if (cached && (fresh || !force)) return cached;
    if (force && Date.now() - jwksCache.fetchedAt < JWKS_MIN_REFETCH_MS) {
      return cached ?? null;
    }
  }
  const response = await fetch(`${teamDomain}/cdn-cgi/access/certs`, {
    headers: { accept: "application/json" },
  });
  if (!response.ok) throw new Error(`JWKS fetch failed with status ${response.status}`);
  const body = (await response.json()) as { keys?: Array<JsonWebKey & { kid?: string }> };
  const keys = new Map<string, CryptoKey>();
  for (const source of body.keys ?? []) {
    if (!source.kid || source.kty !== "RSA" || !source.n || !source.e) continue;
    try {
      const jwk: JsonWebKey = { kty: "RSA", n: source.n, e: source.e, alg: "RS256", ext: true };
      const key = await crypto.subtle.importKey(
        "jwk",
        jwk,
        { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" },
        false,
        ["verify"],
      );
      keys.set(source.kid, key);
    } catch {
      // Skip keys this runtime cannot import.
    }
  }
  jwksCache = { fetchedAt: Date.now(), keys };
  return keys.get(kid) ?? null;
}

async function verifyAccessJwt(token: string, teamDomain: string, audience: string): Promise<boolean> {
  const parts = token.split(".");
  if (parts.length !== 3) return false;
  let header: Record<string, unknown>;
  let payload: Record<string, unknown>;
  try {
    header = decodeJsonPart(parts[0]);
    payload = decodeJsonPart(parts[1]);
  } catch {
    return false;
  }
  if (header.alg !== "RS256" || typeof header.kid !== "string") return false;

  const now = Math.floor(Date.now() / 1000);
  if (typeof payload.exp !== "number" || payload.exp <= now) return false;
  if (typeof payload.nbf === "number" && payload.nbf > now + CLOCK_SKEW_SECONDS) return false;
  if (payload.iss !== teamDomain) return false;
  const aud = payload.aud;
  const audiences = Array.isArray(aud) ? aud : typeof aud === "string" ? [aud] : [];
  if (!audiences.includes(audience)) return false;

  try {
    const kid = header.kid;
    let key = await loadAccessKey(teamDomain, kid, false);
    if (!key) key = await loadAccessKey(teamDomain, kid, true);
    if (!key) return false;
    return await crypto.subtle.verify(
      "RSASSA-PKCS1-v1_5",
      key,
      decodeBase64Url(parts[2]),
      new TextEncoder().encode(`${parts[0]}.${parts[1]}`),
    );
  } catch {
    return false;
  }
}

// Returns a response to send when the client is not authenticated, or null
// when it is. Fail closed: no credential configured means no access.
async function authenticate(request: Request, env: Env): Promise<Response | null> {
  const clientToken = (env.AFLYX_CLIENT_TOKEN ?? "").trim();
  const teamDomainRaw = (env.AFLYX_ACCESS_TEAM_DOMAIN ?? "").trim();
  const audience = (env.AFLYX_ACCESS_AUD ?? "").trim();
  const accessConfigured = teamDomainRaw !== "" || audience !== "";

  if (clientToken === "" && !accessConfigured) {
    return misconfigured("no client authentication is configured (set AFLYX_CLIENT_TOKEN or AFLYX_ACCESS_TEAM_DOMAIN + AFLYX_ACCESS_AUD)");
  }
  if ((teamDomainRaw === "") !== (audience === "")) {
    return misconfigured("AFLYX_ACCESS_TEAM_DOMAIN and AFLYX_ACCESS_AUD must be set together");
  }
  const teamDomain = teamDomainRaw === "" ? null : normalizeTeamDomain(teamDomainRaw);
  if (accessConfigured && !teamDomain) {
    return misconfigured("AFLYX_ACCESS_TEAM_DOMAIN must be an https URL");
  }

  if (clientToken !== "") {
    const match = /^Bearer\s+(.+)$/i.exec(request.headers.get("authorization") ?? "");
    if (!match || !(await constantTimeEqual(match[1].trim(), clientToken))) return unauthorized();
  }
  if (teamDomain && audience) {
    const jwt = request.headers.get("cf-access-jwt-assertion") ?? "";
    if (!jwt || !(await verifyAccessJwt(jwt, teamDomain, audience))) return unauthorized();
  }
  return null;
}

// Edge-only gateway. It never executes shell commands, compiles code, or stores
// the durable task state. Those responsibilities remain in the user's AflyxCode server.
export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/edge-health") {
      return Response.json({ ok: true, role: "edge-gateway", execution: "AflyxCode server-origin" });
    }
    if (!url.pathname.startsWith("/v1/")) return env.ASSETS.fetch(request);
    if (request.method !== "GET" && request.method !== "POST" && request.method !== "PUT") {
      return new Response("Method not allowed", { status: 405 });
    }
    if (!env.AFLYX_ORIGIN || !env.AFLYX_EDGE_TOKEN) {
      return misconfigured("AFLYX_ORIGIN and AFLYX_EDGE_TOKEN are required");
    }
    const denied = await authenticate(request, env);
    if (denied) return denied;

    const origin = new URL(env.AFLYX_ORIGIN);
    origin.pathname = url.pathname;
    origin.search = url.search;
    const headers = new Headers(request.headers);
    // Never forward client-supplied identity or forwarding headers: the edge
    // token below is the only credential the origin must see.
    for (const name of [...headers.keys()]) {
      const lower = name.toLowerCase();
      if (lower === "authorization" || lower.startsWith("cf-access-") || lower.startsWith("x-forwarded-")) {
        headers.delete(name);
      }
    }
    headers.set("Authorization", `Bearer ${env.AFLYX_EDGE_TOKEN}`);
    headers.delete("cookie");
    headers.delete("host");
    const upstream = new Request(origin, {
      method: request.method,
      headers,
      body: request.method === "GET" ? undefined : request.body,
      redirect: "manual",
    });
    const response = await fetch(upstream);
    const out = new Response(response.body, response);
    out.headers.set("X-Aflyx-Edge", "cloudflare");
    out.headers.set("Cache-Control", "no-store");
    return out;
  },
} satisfies ExportedHandler<Env>;
