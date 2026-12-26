const HOST_NAME = "com.aurex.downloader";
interface HostRequest { id: string; command: "ping" | "add_download"; payload: Record<string, unknown>; }
interface HostResponse { id: string; ok: boolean; payload?: Record<string, unknown>; error?: string; }
function requestId(): string {
  return typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `${Date.now()}-${Math.random().toString(36).slice(2)}`;
}
function sendToAurex(request: HostRequest): Promise<HostResponse | undefined> {
  return new Promise((resolve, reject) => chrome.runtime.sendNativeMessage(HOST_NAME, request, response => {
    const err = chrome.runtime.lastError; if (err) reject(new Error(err.message)); else resolve(response as HostResponse | undefined);
  }));
}
async function settings() {
  return await chrome.storage.local.get({ enabled: true, minFileSize: 0, extensions: "" }) as { enabled: boolean; minFileSize: number; extensions: string };
}
function matchesExtension(url: string, list: string): boolean {
  const exts = list.split(",").map(x => x.trim().toLowerCase().replace(/^\./, "")).filter(Boolean);
  if (!exts.length) return true;
  const path = new URL(url).pathname.toLowerCase(); return exts.some(ext => path.endsWith(`.${ext}`));
}
function detectBrowser(): string {
  const ua = typeof navigator !== "undefined" ? navigator.userAgent : "";
  if (ua.includes("Edg/")) return "edge";
  if (ua.includes("Vivaldi/")) return "vivaldi";
  if (ua.includes("Brave")) return "brave";
  return "chrome";
}
function pingHost(): void {
  void sendToAurex({ id: requestId(), command: "ping", payload: { source: "extension", browser: detectBrowser() } }).catch(() => undefined);
}
chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({ id: "aurex-download-link", title: "Download with AUREX", contexts: ["link"] });
  pingHost();
});
chrome.runtime.onStartup.addListener(() => pingHost());
chrome.contextMenus.onClicked.addListener(async info => {
  if (info.menuItemId !== "aurex-download-link" || !info.linkUrl) return;
  const response = await sendToAurex({ id: requestId(), command: "add_download", payload: { source: "extension", browser: detectBrowser(), auto_capture: false, url: info.linkUrl, referrer: info.pageUrl } }).catch(() => undefined);
  void response;
});
chrome.downloads.onCreated.addListener(async item => {
  const url = item.finalUrl || item.url; if (!/^https?:\/\//.test(url)) return;
  const config = await settings(); if (!config.enabled || (item.fileSize || 0) < Number(config.minFileSize) || !matchesExtension(url, config.extensions)) return;
  try {
    let cookie: string | undefined;
    try {
      const cookies = await chrome.cookies.getAll({ url });
      const cookieHeader = cookies.map(({ name, value }) => `${name}=${value}`).join("; ");
      if (cookieHeader) cookie = cookieHeader;
    } catch { /* Cookie access is optional; continue without it. */ }
    const response = await sendToAurex({
      id: requestId(),
      command: "add_download",
      payload: {
        source: "extension",
        browser: detectBrowser(),
        auto_capture: true,
        url: item.url,
        finalUrl: item.finalUrl || undefined,
        mime: item.mime || undefined,
        fileSize: item.fileSize && item.fileSize > 0 ? item.fileSize : undefined,
        filename: item.filename || undefined,
        referrer: item.referrer || undefined,
        cookie,
      },
    });
    if (response && response.ok === true) { await chrome.downloads.cancel(item.id); await chrome.downloads.erase({ id: item.id }); }
  } catch { /* Chrome continues its download when AUREX is unavailable. */ }
});
chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type !== "ping_host") return false;
  sendToAurex({ id: requestId(), command: "ping", payload: { source: "extension", browser: detectBrowser() } }).then(response => sendResponse({ ok: response?.ok === true, response })).catch(error => sendResponse({ ok: false, error: String(error) }));
  return true;
});
