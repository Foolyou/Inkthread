// One tab is one writer. Keep credential material in the HTTP-only cookie.
let binding = "";
const tab = crypto.randomUUID();
export async function post(data, path = "/api") {
  let r;
  try {
    r = await fetch(path, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-ink-tab": tab,
        "x-ink-session": binding,
      },
      body: JSON.stringify(data),
    });
  } catch {
    throw Error("NETWORK");
  }
  if (path === "/api" && r.ok) binding = r.headers.get("x-ink-session") || "";
  if (r.status === 413) throw Error("文件过大");
  let value = await r.json();
  if (value.error) throw Error(value.error);
  return value;
}

export function subscribe(sequence, onClose) {
  const socket = new WebSocket(
    (location.protocol === "https:" ? "wss://" : "ws://") +
      location.host +
      "/events",
  );
  socket.onmessage = (e) => sequence(Number(e.data));
  socket.onclose = onClose;
  return socket;
}
export async function download() {
  const r = await fetch("/export", {
    method: "POST",
    headers: { "x-ink-session": binding },
  });
  if (!r.ok) throw Error("导出失败");
  return r.blob();
}
