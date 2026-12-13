type Env = { DOWNLOADS: R2Bucket; COUNTS: AnalyticsEngineDataset; ASSETS: Fetcher }

const release = "https://github.com/DannyMang/origami/releases/latest/download/Origami.dmg"

export default {
  async fetch(request: Request, env: Env) {
    const key = new URL(request.url).pathname.slice(1)
    const object = await env.DOWNLOADS.get(key).catch(() => undefined)
    if (object === undefined)
      return key === "Origami.dmg"
        ? Response.redirect(release, 302)
        : new Response("Temporarily unavailable", { status: 503, headers: { "retry-after": "60" } })
    if (!object) return env.ASSETS.fetch(request)
    try {
      env.COUNTS.writeDataPoint({
        indexes: [key],
        blobs: [
          request.method,
          object.etag,
          request.cf?.country ?? null,
          request.headers.get("referer"),
          request.headers.get("user-agent"),
        ],
      })
    } catch {}
    const headers = new Headers({ etag: object.httpEtag })
    object.writeHttpMetadata(headers)
    return new Response(object.body, { headers })
  },
}
