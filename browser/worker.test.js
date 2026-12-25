import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { runInNewContext } from "node:vm";

const read = file => readFileSync(new URL(file, import.meta.url), "utf8");

test("extension key and native host use the same ID", () => {
  const { key } = JSON.parse(read("manifest.json"));
  const id = createHash("sha256").update(Buffer.from(key, "base64")).digest("hex")
    .slice(0, 32).replace(/./g, d => "abcdefghijklmnop"[parseInt(d, 16)]);
  assert.ok(read("../src-tauri/src/service/browser.rs").includes("chrome-extension://" + id + "/"));
});

async function download(filename, sendNativeMessage) {
  let decide;
  const noop = () => {};
  const event = { addListener: noop };
  const action = { onClicked: event, setBadgeText: noop, setTitle: noop, setBadgeBackgroundColor: noop };
  const runtime = { sendNativeMessage, onInstalled: event, onStartup: event };
  const downloads = { onDeterminingFilename: { addListener: f => decide = f } };
  runInNewContext(read("worker.js"), { chrome: { action, runtime, downloads }, setTimeout, clearTimeout });
  const calls = [];
  await new Promise(resolve => {
    const async = decide({ filename, url: "https://example.test/" }, result => {
      calls.push(result);
      resolve();
    });
    if (!calls.length) assert.equal(async, true);
  });
  assert.equal(calls.length, 1);
  return calls[0];
}

test("only sends the basename and suggests a non-overwriting download", async () => {
  let request;
  const result = await download("报告.pdf", async (host, message) => {
    request = [host, JSON.stringify(message)];
    return { enabled: true, filename: "Documents/报告-1.pdf" };
  });
  assert.deepEqual(request, ["app.filedirect.downloads", '{"name":"报告.pdf"}']);
  assert.equal(result.filename, "Documents/报告-1.pdf");
  assert.equal(result.conflictAction, "uniquify");
});

test("leaves existing paths alone and falls back for malformed replies or an offline host", async () => {
  let sent = false;
  await download("custom/file.txt", () => { sent = true; });
  assert.equal(sent, false);
  for (const filename of ["../a.pdf", "C:/secret", "a/b/c", null]) {
    assert.equal(await download("a.pdf", async () => ({ enabled: true, filename })), undefined);
  }
  assert.equal(await download("a.pdf", () => Promise.reject()), undefined);
});
