export default {
  async fetch(request: Request, env: { DOWNLOADS: R2Bucket; COUNTS: AnalyticsEngineDataset }) {
    const key = new URL(request.url).pathname.slice(1)
    const object = await env.DOWNLOADS.get(key)
    if (!object) return new Response("Not found", { status: 404 })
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
    const headers = new Headers({ etag: object.httpEtag })
    object.writeHttpMetadata(headers)
    return new Response(object.body, { headers })
  },
}
