export interface Env {
  AFLYX_ORIGIN: string;
  AFLYX_EDGE_TOKEN: string;
  ASSETS: Fetcher;
}

// Edge-only gateway. It never executes shell commands, compiles code, or stores
// the durable task state. Those responsibilities remain in the user's aflyxd.
export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/edge-health") {
      return Response.json({ ok: true, role: "edge-gateway", execution: "aflyxd-origin" });
    }
    if (!url.pathname.startsWith("/v1/")) return env.ASSETS.fetch(request);
    if (request.method !== "GET" && request.method !== "POST" && request.method !== "PUT") {
      return new Response("Method not allowed", { status: 405 });
    }
    const origin = new URL(env.AFLYX_ORIGIN);
    origin.pathname = url.pathname;
    origin.search = url.search;
    const headers = new Headers(request.headers);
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
