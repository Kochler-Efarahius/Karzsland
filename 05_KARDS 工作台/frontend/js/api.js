// api.js —— 本机 JSON 接口封装
export class ApiError extends Error {
  constructor(status, payload, path) {
    const info = (payload && payload.error) || {};
    super(info.message || ("请求失败 " + status));
    this.name = "ApiError";
    this.status = status;
    this.code = info.code || "http_" + status;
    this.detail = info.detail || null;
    this.path = path;
  }
}

export async function api(path, options = {}) {
  const method = options.method || "GET";
  const init = { method, cache: "no-store", headers: {} };
  if (options.body !== undefined) {
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(options.body);
  }
  const res = await fetch(path, init);
  let payload = null;
  try { payload = await res.json(); } catch (e) { payload = null; }
  if (!res.ok) throw new ApiError(res.status, payload, path);
  return payload;
}

export const getHealth = () => api("/api/health");
export const getMeta = () => api("/api/meta");
export const getSettings = () => api("/api/settings");
export const putSettings = (settings) => api("/api/settings", { method: "PUT", body: { settings } });
