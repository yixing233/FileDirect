const host = "app.filedirect.downloads";

async function query(name) {
  let timer;
  try {
    return await Promise.race([
      chrome.runtime.sendNativeMessage(host, { name }),
      new Promise((_, reject) => {
        timer = setTimeout(reject, 2500);
      }),
    ]);
  } catch {
    return { error: true };
  } finally {
    clearTimeout(timer);
  }
}

function status(reply, manual = false) {
  const ready = reply?.enabled === true;
  const title = ready
    ? "FileDirect · 已连接"
    : reply?.enabled === false
      ? "FileDirect · 请开启下载目录的自动整理"
      : "FileDirect · 连接失败，请在客户端重新设置浏览器下载";
  chrome.action.setTitle({ title });
  chrome.action.setBadgeBackgroundColor({ color: ready ? "#138363" : "#C14D20" });
  chrome.action.setBadgeText({ text: ready ? (manual ? "OK" : "") : "!" });
}

const check = async () => status(await query(""), true);
chrome.action.onClicked.addListener(check);
chrome.runtime.onInstalled.addListener(check);
chrome.runtime.onStartup.addListener(check);

chrome.downloads.onDeterminingFilename.addListener(({ filename }, suggest) => {
  // Respect downloads explicitly targeted at another directory.
  if (!filename || /[/\\:]/.test(filename)) {
    suggest();
    return;
  }
  query(filename).then((reply) => {
    const target = reply?.filename;
    if (reply?.enabled && typeof target === "string" &&
        /^[^/\\:]+\/[^/\\:]+$/.test(target) &&
        !target.split("/").some((part) => part === "." || part === "..")) {
      suggest({ filename: target, conflictAction: "uniquify" });
    } else {
      suggest();
    }
    status(reply);
  });
  return true;
});
