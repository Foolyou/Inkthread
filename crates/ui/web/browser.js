import { post as send, subscribe, download } from "./transport.js";
import init, { action } from "./inkthread_ui.js";
const $ = (q) => document.querySelector(q),
  app = $("#app"),
  login = $("#login"),
  panel = $("dialog"),
  tools = $("#tools");
const uid = () => crypto.randomUUID(),
  mobile = () => matchMedia("(max-width:740px)").matches;
const act = (k, q = {}) => action(k, JSON.stringify(q)),
  esc = (s) =>
    String(s ?? "")
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;")
      .replaceAll("'", "&#39;");
const btn = (a, t, k = "", cls = "") =>
  '<button class="' +
  cls +
  '" data-a="' +
  a +
  '" data-k="' +
  esc(k) +
  '">' +
  esc(t) +
  "</button>";
const txt = {
  SPLIT_CHANGED: "续卡后原文有改动，请对照保存草稿",
  SESSION_CHANGED: "其他标签页切换了登录空间，请保留草稿后重新登录",
  LEASE_BUSY: "另一位写作者正在编辑",
  LEASE_LOST: "编辑权已过期",
  VERSION_CONFLICT: "卡片已有新版",
  OBJECT_TOO_LARGE: "单个对象超过容量，请缩短",
  ACCESS_DENIED: "空间名称、口令或初始化密钥有误",
  NETWORK: "连接中断，草稿留在本页",
  LOGIN_REQUIRED: "请重新登录",
  NOT_EMPTY: "导入需要空空间",
  PASSWORD_LENGTH: "口令至少 10 位",
  WORKSPACE_LOCKED: "空间已锁定",
  INVALID_REFERENCE: "引用的卡片不存在",
  INVALID_IMPORT: "旧数据格式有误",
};
let splitConflict = false;
let rememberDevice = false,
  historyOffset = 0,
  scrollTrail = [],
  pickingFile = false;
let s,
  view,
  desk,
  editing = "",
  lease = "",
  timer,
  toastTimer,
  active,
  composing = false,
  serial = Promise.resolve(),
  socket,
  viewport = {},
  pending = false,
  logged = false,
  range,
  loading = false;
const chain = (f) => {
  serial = serial.then(f).catch((e) => {
    note(txt[e.message] || e.message, 6500);
    console.warn("Operation failed", e.message);
  });
};
function note(msg, ms = 2500) {
  $("output").textContent = msg;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ($("output").textContent = ""), ms);
}
async function post(...args) {
  try {
    return await send(...args);
  } catch (e) {
    if (
      ["LOGIN_REQUIRED", "WORKSPACE_LOCKED"].includes(e.message) &&
      logged &&
      view &&
      !editing
    )
      location.reload();
    throw e;
  }
}
const api = (type, q = {}) => post({ type, ...q });
const write = (type, q = {}) =>
  post(JSON.parse(act("request", { type, operation_id: uid(), payload: q })));
function state() {
  s = JSON.parse(act("state"));
  view = s.view;
  desk = view.desks.find((x) => x.id === s.desk);
}
function transform() {
  const p = (viewport[s.desk] ??= { x: 0, y: 0, z: mobile() ? 0.65 : 1 });
  $("#plane").style.transform =
    "translate(" + p.x + "px," + p.y + "px) scale(" + p.z + ")";
  return p;
}
function draw() {
  state();
  app.innerHTML = act("render");
  transform();
  pending = false;
  if (rememberDevice)
    try {
      localStorage.setItem(
        "ink:" + view.epoch,
        JSON.stringify({ viewport, session: JSON.parse(act("session")) }),
      );
    } catch {}
  document.querySelectorAll("article").forEach((c) => {
    if (c.dataset.id === s.focus) c.classList.add("current");
  });
}
async function sync(full = false) {
  if (!logged) return;
  const q = await post(JSON.parse(act("pull", { full })));
  if (act("sync", q) === "resync") act("sync", await api("snapshot"));
  state();
}
async function start() {
  logged = true;
  try {
    await sync(true);
  } catch (e) {
    logged = false;
    throw e;
  }
  login.hidden = true;
  try {
    const pref = JSON.parse(localStorage.getItem("ink:" + view.epoch));
    if (pref) {
      rememberDevice = true;
      act("resume", pref.session);
      viewport = pref.viewport || {};
      state();
    }
  } catch {}
  if (mobile()) act("open", { box: "@" });
  draw();
  connect();
}
function connect() {
  if (!logged) return;
  socket = subscribe(
    (n) => {
      if (n !== view.seq) refresh();
    },
    () => {
      if (logged) setTimeout(connect, 3000);
    },
  );
}
function refresh() {
  chain(async () => {
    const seq = view?.seq;
    await sync();
    if (seq === view.seq) return;
    if (editing || composing || panel.open) {
      pending = true;
      return;
    }
    draw();
  });
}
setInterval(() => {
  if (logged && socket?.readyState !== 1) refresh();
}, 20000);
document.addEventListener("visibilitychange", () => {
  if (logged && !document.hidden) refresh();
});
window.onbeforeunload = (e) => {
  if (editing && act("dirty") === "true") {
    e.preventDefault();
    e.returnValue = "";
  }
};
function modal(title, html) {
  panel.innerHTML =
    btn("dismiss", "×", "", "exit") + "<h3>" + esc(title) + "</h3>" + html;
  if (!panel.open) panel.showModal();
}
function markdown(root) {
  const walk = (n) => {
    if (n.nodeType === 3) return n.nodeValue;
    if (n.dataset?.md) return n.dataset.md;
    const body = [...n.childNodes].map(walk).join("");
    switch (n.tagName) {
      case "STRONG":
      case "B":
        return "**" + body + "**";
      case "EM":
      case "I":
        return "*" + body + "*";
      case "CODE":
        return "`" + body + "`";
      case "PRE":
        return "\n```\n" + n.textContent + "\n```\n";
      case "A":
        return "[" + body + "](" + n.getAttribute("href") + ")";
      case "BLOCKQUOTE":
        return "> " + body;
      case "LI":
        return (n.parentNode.tagName === "OL" ? "1. " : "- ") + body + "\n";
      case "H3":
        return "### " + body;
      case "BR":
        return n.parentNode.childNodes.length === 1 ? "" : "\n";
      case "DIV":
      case "P":
        return (
          (n.previousSibling ? (n.tagName === "P" ? "\n\n" : "\n") : "") + body
        );
      default:
        return body;
    }
  };
  return [...root.childNodes].map(walk).join("").replaceAll("\u00a0", " ");
}
function input(el) {
  const field = el.dataset.field;
  if (!field || !editing) return;
  const value = el.isContentEditable ? markdown(el) : el.value;
  act("input", { field, value });
  note("尚未保存");
  clearTimeout(timer);
  if (!composing) timer = setTimeout(() => chain(() => save(false)), 700);
}
function conflict(error) {
  const draft = JSON.parse(act("copy"));
  const current = view.cards[editing];
  modal(
    txt[error] || error,
    "<small>草稿仍在本页</small><pre>" +
      esc(draft.title + "\n" + draft.front + "\n" + draft.back) +
      "</pre><small>远端</small><pre>" +
      esc(current?.front + "\n" + current?.back) +
      "</pre>" +
      (splitConflict ? "" : btn("retry", "重试")) +
      btn("duplicate", "另存为新卡", "", "primary") +
      btn("discard", "放弃草稿"),
  );
}
async function acquire() {
  const r = await api("lease_acquire", { id: editing });
  lease = r.lease;
  act("lease", r);
}
async function begin(el) {
  const id = el.closest("article").dataset.id;
  if (editing !== id) {
    if (editing) await finish();
    editing = id;
    act("begin", { id });
    try {
      await acquire();
    } catch (e) {
      note(txt[e.message] || e.message);
    }
  }
  active = el;
  tools.hidden = !["front", "back"].includes(el.dataset.field);
}
async function save(exit) {
  clearTimeout(timer);
  if (!editing || composing) return;
  if (splitConflict) {
    conflict("SPLIT_CHANGED");
    throw Error("SPLIT_CHANGED");
  }
  try {
    if (!lease && act("dirty") === "true") await acquire();
    while (act("dirty") === "true") {
      const q = JSON.parse(act("save", { id: uid() }));
      if (!q) throw Error("LEASE_LOST");
      let r;
      try {
        r = await post(q);
      } catch (e) {
        act("ack", { error: e.message });
        throw e;
      }
      // A lost snapshot fetch must replay the original operation, including its receipt.
      try {
        await sync();
      } catch (e) {
        act("ack", { error: "NETWORK" });
        throw e;
      }
      act("ack", r);
      pending = true;
      note("已保存");
      if (r.continuations.length) {
        // Keep the active DOM until the last IME transaction has settled.
        if (composing)
          await new Promise((resolve) =>
            app.addEventListener("compositionend", resolve, { once: true }),
          );
        const id = r.continuations.at(-1);
        const patch = JSON.parse(act("continuation", { sent: q, id }));
        if (patch?.error) {
          splitConflict = true;
          throw Error("SPLIT_CHANGED");
        }
        const field = patch?.field || active?.dataset.field || "front";
        const old = { id: editing, lease };
        lease = "";
        editing = "";
        active = null;
        tools.hidden = true;
        act("end");
        if (s.rail) act("jump", { id });
        else center(id);
        if (field === "back" && !JSON.parse(act("session")).backs.includes(id))
          act("back", { id });
        draw();
        if (patch) {
          const root = $(s.rail ? "#reader" : "main");
          const el = root.querySelector(
            'article[data-id="' +
              CSS.escape(id) +
              '"] [data-field="' +
              field +
              '"]',
          );
          if (el) el.textContent = patch.value;
          editing = id;
          act("begin", { id });
          act("input", patch);
          active = el;
        }
        if (!exit) focusCard(id, field);
        await api("lease_release", old).catch(() => {});
        if (patch) {
          await acquire();
          continue;
        }
        return;
      }
    }
  } catch (e) {
    if (e.message === "LEASE_LOST") lease = "";
    await sync().catch(() => {});
    conflict(e.message);
    throw e;
  }
}
async function release() {
  splitConflict = false;
  if (lease) await api("lease_release", { id: editing, lease }).catch(() => {});
  editing = "";
  active = null;
  lease = "";
  tools.hidden = true;
  act("end");
}
async function finish() {
  if (composing) throw Error("请先完成输入");
  if (editing) {
    await save(true);
    await release();
  }
}
setInterval(() => {
  if (editing && lease)
    chain(async () => {
      if (lease)
        try {
          await api("lease_renew", { id: editing, lease });
        } catch (e) {
          lease = "";
          note("请重新获取编辑权");
        }
    });
}, 15000);
app.addEventListener("focusin", (e) => {
  if (e.target.dataset.field) chain(() => begin(e.target));
});
app.addEventListener("focusout", (e) => {
  if (!e.target.dataset.field) return;
  setTimeout(() => {
    if (
      !editing ||
      panel.open ||
      pickingFile ||
      document.activeElement.closest("article")?.dataset.id === editing
    )
      return;
    chain(async () => {
      await finish();
      if (pending) {
        draw();
        pending = false;
      }
    });
  }, 100);
});
app.addEventListener("compositionstart", () => (composing = true));
app.addEventListener("compositionend", (e) => {
  composing = false;
  if (e.target.closest("article")?.dataset.id === editing) input(e.target);
  else chain(() => input(e.target));
});
app.oninput = (e) => {
  const el = e.target;
  if (!el.dataset.field) return;
  const immediate = el.closest("article")?.dataset.id === editing;
  if (immediate) input(el);
  chain(() => {
    if (!immediate && el.closest("article")?.dataset.id === editing) input(el);
    if (!composing && e.data === "[" && el.isContentEditable) {
      const sel = getSelection(),
        n = sel.anchorNode,
        i = sel.anchorOffset;
      if (n?.nodeType === 3 && i >= 2 && n.data.slice(i - 2, i) === "[[") {
        range = document.createRange();
        range.setStart(n, i - 2);
        range.setEnd(n, i);
        choose(editing);
      }
    }
  });
};
app.onpaste = (e) => {
  if (!e.target.isContentEditable) return;
  e.preventDefault();
  document.execCommand(
    "insertText",
    false,
    e.clipboardData.getData("text/plain"),
  );
};
app.ondrop = (e) => {
  if (e.target.isContentEditable) e.preventDefault();
};
function focusCard(id, field = "front") {
  const el = $(
    (s.rail ? "#reader " : "main ") +
      'article[data-id="' +
      CSS.escape(id) +
      '"] [data-field="' +
      field +
      '"]',
  );
  if (!el) return;
  el.focus();
  if (el.isContentEditable) {
    const r = document.createRange();
    r.selectNodeContents(el);
    r.collapse(false);
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(r);
  }
}
function center(id) {
  const p = transform(),
    pt = desk.p[id];
  if (!pt) return;
  p.x = innerWidth / 2 - (pt[0] + 212) * p.z;
  p.y = $("main").clientHeight / 2 - (pt[1] + 170) * p.z;
  transform();
}
function locationForNew() {
  const p = transform();
  let x = Math.round((innerWidth / 2 - p.x) / p.z - 212),
    y = Math.max(
      14,
      Math.round(($("main").clientHeight / 2 - p.y) / p.z - 180),
    );
  while (
    Object.values(desk.p).some(
      ([a, b]) => Math.abs(a - x) < 32 && Math.abs(b - y) < 32,
    )
  ) {
    x += 38;
    y += 38;
  }
  return { desk_id: desk.id, x, y, z: view.seq + 2 };
}
async function mutate(kind, q) {
  const r = await write(kind, q);
  await sync();
  return r;
}
function searchList(query, exclude = "") {
  const q = query.toLowerCase();
  return view.order
    .map((k) => view.cards[k])
    .filter(
      (c) =>
        c.id !== exclude &&
        !c.deleted &&
        [
          c.front,
          c.back,
          c.title,
          c.num,
          view.boxes.find((b) => b.id === c.box_id)?.name || "",
        ]
          .join(" ")
          .toLowerCase()
          .includes(q),
    )
    .slice(0, 80)
    .map((c) =>
      btn(
        exclude ? "insert" : "result",
        (c.num + " " + (c.title || c.front || "无题")).slice(0, 55),
        c.id,
        "row",
      ),
    )
    .join("");
}
function choose(exclude = "") {
  modal(
    exclude ? "引用卡片" : "查找卡片",
    '<input id="query" placeholder="编号、标题、正文、盒名">' +
      (exclude ? "" : btn("all", "翻阅搜索结果")) +
      '<div id="results">' +
      searchList("", exclude) +
      "</div>",
  );
  $("#query").oninput = (e) =>
    ($("#results").innerHTML = searchList(e.target.value, exclude));
  $("#query").focus();
}
function insert(text) {
  active.focus();
  if (range) {
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    range = null;
  }
  document.execCommand("insertText", false, text);
}
function remember() {
  if (getSelection().rangeCount)
    range = getSelection().getRangeAt(0).cloneRange();
}
tools.innerHTML = [
  ["**", "粗体"],
  ["*", "斜体"],
  ["- ", "列表"],
  ["> ", "引文"],
  ["`", "代码"],
  ["$", "公式"],
  ["link", "链接"],
  ["ref", "引用"],
  ["image", "图片"],
]
  .map(([k, t]) => btn("format", t, k))
  .join("");
tools.onpointerdown = (e) => e.preventDefault();
function format(k) {
  if (!active) return;
  remember();
  const t = getSelection().toString();
  if (k === "ref") {
    choose(editing);
    return;
  }
  if (k === "link") {
    const url = prompt("网页地址", "https://");
    if (url) insert("[" + (t || "链接") + "](" + url + ")");
    return;
  }
  if (k === "image") {
    pickingFile = true;
    selectFile("image/png,image/gif,image/jpeg,image/webp", async (file) => {
      if (file.size > 8000000) throw Error("图片过大");
      const reader = new FileReader();
      reader.onload = () =>
        chain(async () => {
          const r = await write("asset_put", {
            data: reader.result.split(",")[1],
          });
          insert("![](asset:" + r.id + ")");
        });
      reader.readAsDataURL(file);
    });
    return;
  }
  insert(k + (t || "文字") + (k.endsWith(" ") ? "" : k));
}
function selectFile(accept, cb) {
  const file = document.createElement("input");
  file.oncancel = () => (pickingFile = false);
  file.type = "file";
  file.accept = accept;
  file.onchange = () => {
    pickingFile = false;
    if (file.files[0]) chain(() => cb(file.files[0]));
  };
  file.click();
}
async function settings() {
  const info = await api("token_list"),
    cfg = view.settings;
  const mode = (f) =>
    "<label>" +
    (f === "front" ? "正面" : "背面") +
    '<select id="' +
    f +
    'Mode">' +
    ["自由增长", "固定尺寸滚动", "物理限制"]
      .map(
        (t, i) =>
          "<option " +
          (i === (cfg[f] ? 2 : cfg["scroll_" + f] ? 1 : 0) ? "selected" : "") +
          ">" +
          t +
          "</option>",
      )
      .join("") +
    '</select><input type="number" min="1" max="100000" value="' +
    (cfg[f] || 300) +
    '" id="' +
    f +
    'Max"></label>';
  modal(
    "空间设置",
    "<label><input id=remember type=checkbox " +
      (rememberDevice ? "checked" : "") +
      "> 在此设备记住翻阅位置和桌面视口</label>" +
      mode("front") +
      mode("back") +
      btn("config", "保存容量", "", "primary") +
      "<hr>" +
      btn("trash", "回收站") +
      btn("backup", "创建备份") +
      btn("import", "导入旧数据") +
      btn("export", "可读导出") +
      btn("password", "修改口令") +
      (info.encrypted ? btn("lock", "锁定空间") : "") +
      btn("logout", "退出登录") +
      "<hr> MCP " +
      btn("token", "签发令牌") +
      Object.entries(info.tokens)
        .map(([k, t]) => btn("revoke", "撤销 · " + t.name, k, "row"))
        .join(""),
  );
}
async function command(a, k) {
  if (a === "format") return format(k);
  if (a === "insert") {
    panel.close();
    insert("[[" + k + "]]");
    return;
  }
  if (a === "dismiss") {
    panel.close();
    if (pending && !editing) draw();
    return;
  }
  if (a === "retry") {
    panel.close();
    await save(false);
    return;
  }
  if (a === "discard") {
    if (!confirm("放弃本页草稿？")) return;
    await release();
    panel.close();
    await sync();
    draw();
    return;
  }
  if (a === "duplicate") {
    const copy = JSON.parse(act("copy"));
    const r = await mutate("card_create", {
      ...copy,
      ...locationForNew(),
      continue: true,
    });
    await release();
    panel.close();
    act("open", { box: "@", id: r.id });
    draw();
    return;
  }
  if (a === "cite" && editing === k && tools.hidden === false) {
    remember();
    choose(k);
    return;
  }
  const query = $("#query")?.value || "";
  await finish();
  panel.close();
  const c = view.cards[k],
    b = view.boxes.find((x) => x.id === k),
    rev = c?.revision;
  const desc = c?.title || c?.num || c?.front.slice(0, 24) || "无题";
  const place = async (id) => {
    if (!desk.p[id])
      await mutate("desk_place", {
        id,
        ...locationForNew(),
        base_revision: desk.revision,
      });
    center(id);
  };
  const cardWrite = (type, data = {}) =>
    mutate("card_" + type, { id: k, ...data });
  const boxWrite = (type, data = {}) =>
    mutate("box_" + type, { id: k, ...data });
  const deskWrite = (type, data = {}) => mutate("desk_" + type, { ...data });
  switch (a) {
    case "open":
    case "box":
      act("open", { box: k });
      break;
    case "boxes":
      return modal(
        "卡片盒",
        view.boxes
          .filter((x) => !x.deleted)
          .map((x) => btn("box", x.name, x.id, "row"))
          .join("") +
          btn("box", "未归档", "_") +
          btn("newbox", "＋ 新盒子"),
      );
    case "search":
      return choose();
    case "result":
    case "all":
      act("search", { value: query });
      if (k) act("jump", { id: k });
      break;
    case "turn":
      act("turn", { delta: Number(k) });
      break;
    case "jump":
      act("jump", { id: k });
      break;
    case "goto":
      if (!c || c.deleted) throw Error("目标已删除");
      if (s.rail) {
        scrollTrail.push($("#reader .sheet")?.scrollTop || 0);
        act("goto", { id: k });
      } else await place(k);
      break;
    case "return":
      act("return");
      draw();
      if ($("#reader .sheet"))
        $("#reader .sheet").scrollTop = scrollTrail.pop() || 0;
      return;
    case "overview":
    case "close":
      act("open", { box: "" });
      break;
    case "take":
      if (k) await place(k);
      if (mobile()) act("open", { box: "" });
      break;
    case "back":
      act("back", { id: k });
      break;
    case "new":
    case "after": {
      const box_id =
        a === "after"
          ? c.box_id
          : view.boxes.some((x) => x.id === s.rail)
            ? s.rail
            : "";
      const id = (
        await mutate("card_create", {
          box_id,
          anchor: a === "after" ? k : "",
          ...(!s.rail || s.rail === "@" || s.rail === "*"
            ? locationForNew()
            : {}),
        })
      ).id;
      if (mobile() || s.rail)
        act("open", { box: s.rail && s.rail !== "*" ? s.rail : "@", id });
      else center(id);
      draw();
      focusCard(id);
      return;
    }
    case "menu":
      return modal(
        desc,
        btn("after", "下方插卡", k) +
          btn("up", "前移", k) +
          btn("down", "后移", k) +
          btn("connect", "桌面连线", k) +
          btn("remove", "收起", k) +
          btn("delete", "删除", k),
      );
    case "up":
    case "down": {
      const list = view.order.filter(
        (id) => !view.cards[id].deleted && view.cards[id].box_id === c.box_id,
      );
      const anchor = list[list.indexOf(k) + (a === "up" ? -1 : 1)];
      if (anchor)
        await mutate("box_move", {
          id: k,
          box_id: c.box_id,
          anchor,
          before: a === "up",
          base_revision: rev,
        });
      break;
    }
    case "cite":
      draw();
      focusCard(k);
      setTimeout(() => {
        remember();
        choose(k);
      }, 60);
      return;
    case "delete":
      if (confirm("将这张卡片移到回收站？")) await cardWrite("delete");
      break;
    case "remove":
      await deskWrite("remove", { id: k });
      break;
    case "connect":
      return modal(
        "连线或取消连线",
        Object.keys(desk.p)
          .filter((id) => id !== k && !view.cards[id].deleted)
          .map((id) =>
            btn(
              "edge",
              (desk.edges.some((e) => e.includes(k) && e.includes(id))
                ? "断开 · "
                : "连接 · ") +
                (view.cards[id].title || view.cards[id].front || "无题").slice(
                  0,
                  30,
                ),
              JSON.stringify([k, id]),
              "row",
            ),
          )
          .join("") || "请再取一张卡片到桌面。",
      );
    case "edge": {
      const [id, other] = JSON.parse(k);
      await deskWrite(
        desk.edges.some((e) => e.includes(id) && e.includes(other))
          ? "remove"
          : "connect",
        { id, other },
      );
      break;
    }
    case "older":
    case "history": {
      historyOffset = a === "older" ? historyOffset + 40 : 0;
      const rows = await api("card_history", { id: k, offset: historyOffset });
      return modal(
        "版本历史",
        rows
          .map(
            (r) =>
              "<details><summary>v" +
              r.card.revision +
              " · " +
              esc(r.source) +
              " · " +
              new Date(r.time * 1000).toLocaleString() +
              "</summary><pre>" +
              esc([r.card.title, r.card.front, r.card.back].join("\n")) +
              "</pre>" +
              btn("version", "恢复此版本", k + ":" + r.card.revision) +
              "</details>",
          )
          .join("") + (rows.length === 40 ? btn("older", "更早的版本", k) : ""),
      );
    }
    case "version": {
      const [id, version] = k.split(":");
      await mutate("card_restore", {
        id,
        revision: +version,
        base_revision: view.cards[id].revision,
      });
      break;
    }
    case "newbox": {
      const name = prompt("盒子名称");
      if (name) {
        const r = await mutate("box_create", { name });
        act("open", { box: r.id });
      }
      break;
    }
    case "boxmenu":
      if (!b) return command("boxes", "");
      return modal(
        b.name,
        btn("rename", "改名", k) +
          btn("sort", b.sort === "number" ? "手工排序" : "按编号排列", k) +
          btn("dissolve", "解散", k) +
          btn("group", "整盒删除", k),
      );
    case "rename": {
      const name = prompt("盒子名称", b.name);
      if (name) await boxWrite("update", { name });
      break;
    }
    case "sort":
      await boxWrite("update", {
        sort: b.sort === "number" ? "manual" : "number",
      });
      break;
    case "dissolve":
    case "group":
      if (
        confirm(
          "共 " +
            s.deck.length +
            " 张卡片。" +
            (a === "group" ? "整盒移入回收站？" : "卡片移至未归档？"),
        )
      ) {
        await boxWrite("delete", { group: a === "group" });
        act("open", { box: "" });
      }
      break;
    case "desks":
      return modal(
        "桌面",
        view.desks.map((d) => btn("desk", d.name, d.id, "row")).join("") +
          btn("newdesk", "新桌面") +
          btn("renamedesk", "改名") +
          btn("deldesk", "删除当前桌面"),
      );
    case "newdesk": {
      const name = prompt("桌面名称");
      if (name) act("desk", await mutate("desk_create", { name }));
      break;
    }
    case "renamedesk": {
      const name = prompt("桌面名称", desk.name);
      if (name) await deskWrite("update", { name });
      break;
    }
    case "deldesk":
      if (confirm("删除桌面布局并保留全部卡片？")) await deskWrite("delete");
      break;
    case "desk":
      act("desk", { id: k });
      break;
    case "home":
      delete viewport[s.desk];
      break;
    case "zoom":
      zoom(Number(k) * 0.1, innerWidth / 2, $("main").clientHeight / 2);
      return;
    case "settings":
      return settings();
    case "config": {
      rememberDevice = $("#remember").checked;
      if (!rememberDevice)
        try {
          localStorage.removeItem("ink:" + view.epoch);
        } catch {}
      const settings = {};
      for (const f of ["front", "back"]) {
        const mode = $("#" + f + "Mode").selectedIndex;
        settings[f] =
          mode === 2
            ? Math.max(1, Math.min(100000, Number($("#" + f + "Max").value)))
            : 0;
        settings["scroll_" + f] = mode === 1;
      }
      await mutate("settings", { base_revision: view.seq, settings });
      break;
    }
    case "trash":
      return modal(
        "回收站",
        view.boxes
          .filter((x) => x.deleted)
          .map((x) => btn("restorebox", "恢复盒子 · " + x.name, x.id, "row"))
          .join("") +
          Object.values(view.cards)
            .filter((x) => x.deleted)
            .map((x) =>
              btn(
                "restore",
                "恢复 · " + (x.title || x.front || "无题").slice(0, 30),
                x.id,
                "row",
              ),
            )
            .join("") +
          btn("empty", "清空回收站"),
      );
    case "restorebox":
      await boxWrite("restore");
      break;
    case "restore":
      await cardWrite("restore");
      break;
    case "empty":
      if (confirm("永久清除回收站及对应历史？"))
        await mutate("trash_empty", { confirm: true, base_revision: view.seq });
      break;
    case "token": {
      const name = prompt("令牌名称");
      if (!name) return;
      const days = prompt("有效天数，0 表示长期有效", "30");
      if (days === null || !/^\d{1,4}$/.test(days)) return;
      const r = await api("token_create", {
        name,
        expires: +days
          ? Math.floor(Date.now() / 1000) + 86400 * Number(days)
          : 0,
      });
      return modal(
        "令牌仅显示一次",
        "<textarea readonly>" + esc(r.token) + "</textarea>",
      );
    }
    case "revoke":
      if (confirm("撤销此令牌？")) await api("token_revoke", { id: k });
      break;
    case "backup":
      return modal(
        "备份已保存到服务器",
        "备份编号<br>" + esc((await api("backup")).backup),
      );
    case "password":
      return modal(
        "修改口令",
        '<input type="password" id="current" placeholder="原口令"><input id="password" type="password" placeholder="新口令，至少 10 位">' +
          btn("change", "修改并撤销全部会话和令牌"),
      );
    case "change":
      await api("password", {
        current: $("#current").value,
        password: $("#password").value,
      });
      location.reload();
      return;
    case "lock":
    case "logout":
      await api(a);
      location.reload();
      return;
    case "import":
      return selectFile("application/json", async (file) => {
        const data = JSON.parse(await file.text());
        if (
          confirm(
            "导入 " +
              data.boxes.length +
              " 个盒子、" +
              data.cards.length +
              " 张卡片、" +
              data.desks.length +
              " 个桌面？",
          )
        ) {
          await mutate("import", { data });
          draw();
        }
      });
    case "export":
      if (confirm("下载包含明文卡片和布局和附件的 TAR？请在可信设备保存。")) {
        const el = document.createElement("a");
        el.href = URL.createObjectURL(await download());
        el.download = "Inkthread.tar";
        el.click();
        setTimeout(() => URL.revokeObjectURL(el.href), 1000);
      }
      return;
  }
  draw();
}
document.addEventListener("click", (e) => {
  const b = e.target.closest("button[data-a]");
  if (b) {
    e.preventDefault();
    chain(() => command(b.dataset.a, b.dataset.k));
    return;
  }
  const card = e.target.closest("main article");
  if (mobile() && card && !e.target.closest("header"))
    chain(async () => {
      await finish();
      act("open", { box: "@", id: card.dataset.id });
      draw();
    });
});
document.onkeydown = (e) => {
  if (panel.open || e.target.closest("input,select,textarea,[contenteditable]"))
    return;
  if (e.key === "Escape" && s?.rail) chain(() => command("close"));
  if (s?.rail && ["ArrowLeft", "ArrowRight"].includes(e.key))
    chain(() => command("turn", e.key === "ArrowLeft" ? -1 : 1));
};
app.onchange = (e) => {
  if (e.target.id === "strip")
    chain(async () => {
      await finish();
      act("turn", { index: +e.target.value });
      draw();
    });
};
let dragging,
  touch,
  wheel = 0,
  pinch;
function zoom(step, x, y) {
  const p = transform(),
    z = Math.min(2, Math.max(0.25, p.z + step));
  p.x = x - ((x - p.x) * z) / p.z;
  p.y = y - ((y - p.y) * z) / p.z;
  p.z = z;
  transform();
}
app.onwheel = (e) => {
  if (e.target.closest("main") && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    zoom(
      -e.deltaY / 600,
      e.clientX,
      e.clientY - $("main").getBoundingClientRect().top,
    );
    return;
  }
  if (!e.target.closest("#rail") || editing) return;
  const sheet = e.target.closest(".sheet");
  if (
    sheet &&
    (e.deltaY < 0
      ? sheet.scrollTop > 0
      : sheet.scrollTop + sheet.clientHeight < sheet.scrollHeight - 1)
  ) {
    wheel = Date.now();
    return;
  }
  if (Date.now() - wheel > 360 && Math.abs(e.deltaY) > 12)
    chain(() => command("turn", Math.sign(e.deltaY)));
  wheel = Date.now();
};
app.onpointerdown = (e) => {
  if (e.target.closest("button,input,select,a")) return;
  const header = e.target.closest(".handle"),
    el = e.target.closest("article");
  if (e.target.closest("#reader")) touch = [e.clientX, e.clientY];
  if (!header && !e.target.matches("main,#split")) return;
  const p = transform(),
    pos = desk.p[el?.dataset.id] || [0, 0];
  dragging = {
    x: e.clientX,
    y: e.clientY,
    el,
    reader: !!e.target.closest("#reader"),
    split: e.target.id === "split",
    px: p.x,
    py: p.y,
    start: pos,
  };
  e.target.setPointerCapture(e.pointerId);
};
app.onpointermove = (e) => {
  if (!dragging) return;
  const d = dragging,
    p = transform(),
    x = e.clientX - d.x,
    y = e.clientY - d.y;
  if (d.split) {
    document.documentElement.style.setProperty(
      "--rail",
      Math.min(innerHeight - 130, Math.max(215, e.clientY - 66)) + "px",
    );
    return;
  }
  if (d.reader) return;
  if (d.el) {
    d.pos = [d.start[0] + x / p.z, d.start[1] + y / p.z];
    d.el.style.left = d.pos[0] + "px";
    d.el.style.top = d.pos[1] + "px";
  } else {
    p.x = d.px + x;
    p.y = d.py + y;
    transform();
  }
};
app.onpointerup = (e) => {
  const d = dragging;
  dragging = null;
  if (d?.reader && e.clientY > $("main").getBoundingClientRect().top) {
    touch = null;
    chain(() => command("take", s.focus));
    return;
  }
  if (touch && !editing) {
    const dx = e.clientX - touch[0],
      dy = e.clientY - touch[1];
    if (Math.abs(dx) > 60 && Math.abs(dx) > Math.abs(dy))
      chain(() => command("turn", dx < 0 ? 1 : -1));
  }
  touch = null;
  if (d?.pos) {
    const id = d.el.dataset.id,
      to = document
        .elementFromPoint(e.clientX, e.clientY)
        ?.closest("[data-a=box]");
    chain(async () => {
      await finish();
      if (to) {
        await mutate("box_move", {
          id,
          base_revision: view.cards[id].revision,
          box_id: to.dataset.k === "_" ? "" : to.dataset.k,
        });
        await command("remove", id);
      } else {
        await mutate("desk_place", {
          desk_id: desk.id,
          id,
          x: d.pos[0],
          y: d.pos[1],
          z: view.seq + 2,
          base_revision: desk.revision,
        });
        draw();
      }
    });
  }
};
app.onpointercancel = () => {
  dragging = touch = null;
};
app.addEventListener(
  "touchmove",
  (e) => {
    if (e.touches.length !== 2 || !e.target.closest("main")) return;
    e.preventDefault();
    dragging = null;
    const [a, b] = e.touches,
      n = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
    if (pinch)
      zoom(
        (n / pinch - 1) * transform().z,
        (a.clientX + b.clientX) / 2,
        (a.clientY + b.clientY) / 2,
      );
    pinch = n;
  },
  { passive: false },
);
app.ontouchend = () => (pinch = null);
login.onsubmit = (e) => {
  e.preventDefault();
  if (loading) return;
  loading = true;
  chain(async () => {
    try {
      const q = Object.fromEntries(new FormData(login));
      q.encrypt = !!q.encrypt;
      await post(q, "/login");
      login.reset();
      await start();
    } finally {
      loading = false;
    }
  });
};
await init();
$("#enter").disabled = false;
$("#enter").textContent = "打开卡片盒";
try {
  await start();
} catch (e) {
  if (e.message !== "LOGIN_REQUIRED") note(txt[e.message] || e.message);
}
