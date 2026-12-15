let port;
let heartbeat;
let revision = 0;

function disconnect() {
  clearInterval(heartbeat);
  port?.disconnect();
  port = undefined;
}

async function update() {
  const request = ++revision;
  const window = await chrome.windows.getLastFocused().catch(() => null);
  if (revision !== request) return;
  if (!window?.focused || window.incognito) {
    disconnect();
    return;
  }
  const [tab] = await chrome.tabs.query({ active: true, windowId: window.id });
  if (revision !== request) return;
  let domain = "";
  if (tab && !tab.incognito && /^https?:\/\//i.test(tab.url || "")) {
    domain = new URL(tab.url).hostname;
  }
  if (!port) {
    const current = chrome.runtime.connectNative("local.wtf.time");
    port = current;
    heartbeat = setInterval(update, 4000);
    current.onDisconnect.addListener(() => {
      void chrome.runtime.lastError;
      if (current === port) disconnect();
    });
  }
  port.postMessage({ domain });
}

chrome.windows.onFocusChanged.addListener(update);
chrome.tabs.onActivated.addListener(update);
chrome.tabs.onUpdated.addListener((_, changes, tab) => {
  if (tab.active && (changes.url || changes.status === "complete")) update();
});
chrome.runtime.onStartup.addListener(update);
chrome.runtime.onInstalled.addListener(update);
