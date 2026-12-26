const statusEl = document.getElementById("status") as HTMLDivElement;
const toggleEl = document.getElementById("toggle") as HTMLInputElement;
const minSizeEl = document.getElementById("min-size") as HTMLInputElement;
const extensionsEl = document.getElementById("extensions") as HTMLInputElement;
const pingBtn = document.getElementById("ping") as HTMLButtonElement;
async function init(): Promise<void> {
  const config = await chrome.storage.local.get({ enabled: true, minFileSize: 0, extensions: "" });
  toggleEl.checked = Boolean(config.enabled); minSizeEl.value = String(config.minFileSize); extensionsEl.value = String(config.extensions);
}
async function save() {
  await chrome.storage.local.set({ enabled: toggleEl.checked, minFileSize: Math.max(0, Number(minSizeEl.value) || 0), extensions: extensionsEl.value });
  statusEl.textContent = "Settings saved.";
}
toggleEl.addEventListener("change", () => void save());
minSizeEl.addEventListener("change", () => void save());
extensionsEl.addEventListener("change", () => void save());
pingBtn.addEventListener("click", () => {
  statusEl.textContent = "Checking AUREX native host…";
  chrome.runtime.sendMessage({ type: "ping_host" }, res => { statusEl.textContent = res?.ok ? `Connected (v${res.response?.payload?.version ?? "0.1.0"})` : "Native host offline or not registered."; });
});
void init();
