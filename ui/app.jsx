import { render } from "solid-js/web";
import {
  createSignal as signal,
  createEffect,
  onMount,
  For,
  Show,
} from "solid-js";
import {
  Search,
  Settings,
  Folder,
  File,
  FileImage,
  FileCode,
  Sun,
  Plus,
  X,
  PanelsTopLeft,
  FolderPlus,
  ArrowUp,
  House,
  Maximize2,
} from "lucide-solid";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";
import worker from "pdfjs-dist/build/pdf.worker.min.mjs?worker&url";
async function pdfPreview(encoded) {
  const pdf = await import("pdfjs-dist");
  pdf.GlobalWorkerOptions.workerSrc = worker;
  const task = pdf.getDocument({
    data: Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0)),
    isEvalSupported: false,
    useWasm: false,
    useSystemFonts: true,
    maxImageSize: 16000000,
  });
  try {
    const page = await (await task.promise).getPage(1);
    const size = page.getViewport({ scale: 1 });
    const viewport = page.getViewport({
      scale: 900 / Math.max(size.width, size.height),
    });
    const canvas = document.createElement("canvas");
    canvas.width = viewport.width;
    canvas.height = viewport.height;
    await page.render({ canvas, viewport }).promise;
    return ["image", canvas.toDataURL().split(",")[1]];
  } finally {
    await task.destroy();
  }
}
const win = getCurrentWindow();
function Icon(p) {
  return p.row.dir ? (
    <Folder color="#efbf76" />
  ) : /\.(jpg|png|webp|jpeg)$/i.test(p.row.name) ? (
    <FileImage color="#b698fa" />
  ) : /\.(rs|js|css|ts)$/i.test(p.row.name) ? (
    <FileCode color="#60dbbd" />
  ) : (
    <File color="#82baff" />
  );
}
import { createMemo, batch } from "solid-js";
import {
  ArrowLeft,
  ArrowRight,
  RefreshCw,
  ChevronRight,
  Star,
  HardDrive,
  Monitor,
  Download,
  Image,
  Files,
  ClipboardPaste,
  Scissors,
  Trash2,
  Pencil,
  PanelRight,
  Minus,
  FolderOpen,
  CheckCheck,
  Pin,
  LayoutGrid,
  List,
  Database,
  Music,
  Video,
  FileText,
  Copy,
  Info,
} from "lucide-solid";
const title = (p) => p?.split("\\").pop() || p;
const size = (n) =>
  n >= 1048576
    ? (n / 1048576).toLocaleString("ru", { maximumFractionDigits: 1 }) + " МБ"
    : Math.ceil(n / 1024) + " КБ";
const kind = (r) =>
  r.dir
    ? "Папка"
    : /\.exe$/i.test(r.name)
      ? "Приложение"
      : r.name.includes(".")
        ? r.name.split(".").pop().toUpperCase() + " файл"
        : "Файл";
const date = (n) =>
  n
    ? new Date(n * 1000).toLocaleString("ru", {
        dateStyle: "short",
        timeStyle: "short",
      })
    : "";
const latin="qwertyuiop[]asdfghjkl;'zxcvbnm,.",rus="йцукенгшщзхъфывапролджэячсмитьбю"
const swap=s=>[...s].map(c=>latin.includes(c)?rus[latin.indexOf(c)]:rus.includes(c)?latin[rus.indexOf(c)]:c).join("")
function App() {
  const savedList=k=>{try{const v=JSON.parse(localStorage[k]||"[]");return Array.isArray(v)?v.filter(x=>typeof x==="string"):[]}catch{return []}}
  const [recent,setRecent]=signal(savedList("lumenQueries"))
  const [prefs,settings]=signal(false),[combo,setCombo]=signal(""),[warning,warn]=signal(""),[tracking,track]=signal(localStorage.track!=="off"),[correct,correctLayout]=signal(localStorage.correct!=="off"),[auto,autoRefresh]=signal(localStorage.auto!=="off"),[peek,peekSearch]=signal(localStorage.peek!=="off");
  async function shortcut(value){
    warn("")
    try{const actual=await invoke("hotkey",{combo:value||null});setCombo(actual);if(value)localStorage.shortcut=actual}
    catch(e){warn(String(e));setCombo(await invoke("hotkey",{combo:null}))}
  }
  function remember(items){setRecent(items);localStorage.lumenQueries=JSON.stringify(items)}
  const [tabs, T] = signal([]),
    [tab, I] = signal(0),
    [home, H] = signal(""),
    [drives, D] = signal([]),
    [data, R] = signal([]),
    [selected, S] = signal([]),
    [q, Q] = signal(""),
    [global, G] = signal(false),
    [rev, V] = signal(0),
    [error, E] = signal(""),
    [offset, O] = signal(0),
    [sort, A] = signal(["name", 1]),
    [preview, P] = signal(null),
    [show, J] = signal(false),
    [grid, L] = signal(false),
    [address, U] = signal(false),
    [edit, M] = signal(null),
    [menu, N] = signal(null),
    [clip, K] = signal(),
    [ribbon, B] = signal(""),
    [status, Z] = signal("Индексация профиля…"),
    [live, W] = signal(false),
    [busy, F] = signal(false),
    [dark, Y] = signal(localStorage.theme === "dark"),
    [pins, save] = signal(savedList("pins"));
  let view,
    input,
    addr,
    seq = 0,
    token = 0,
    anchor = 0,
    waiting = false,
    loading = false;
  const current = () => tabs()[tab()],
    path = () => current()?.path || "",
    focus = () => selected()[0],
    split = () => path().split("\\").filter(Boolean),
    step = () => (grid() ? 88 : 26);
  const rows = createMemo(() => {
    let a = data(),
      key = q().trim().toLowerCase();
    if (global() && key) return a;
    if (key){const alt=correct()?swap(key):key; a = a.filter((r) => {const name=r.name.toLowerCase();return name.includes(key)||name.includes(alt)});}
    const [field, dir] = sort();
    const val = (r) => (field === "type" ? kind(r) : r[field]);
    const cmp = new Intl.Collator("ru", { numeric: true, sensitivity: "base" });
    return [...a].sort(
      (a, b) =>
        b.dir - a.dir ||
        dir *
          (typeof val(a) === "number"
            ? val(a) - val(b)
            : cmp.compare(val(a), val(b))),
    );
  });
  const chosen = createMemo(() => new Set(selected().map((r) => r.path)));
  const reload = () => V((v) => v + 1);
  const change = (t) => T(tabs().map((v, i) => (i === tab() ? t : v)));
  function reset() {
    G(false);
    Q("");
    U(false);
    N(null);
    B("");
  }
  function go(p) {
    if (!p) return;
    batch(() => {
      if (p !== path())
        change({ path: p, back: [...current().back, path()], next: [] });
      reset();
    });
  }
  function history(side) {
    let t = current(),
      other = side === "back" ? "next" : "back";
    if (!t?.[side].length) return;
    batch(() => {
      change({
        path: t[side].at(-1),
        [side]: t[side].slice(0, -1),
        [other]: [...t[other], path()],
      });
      reset();
    });
  }
  function add(p = path()) {
    batch(() => {
      T([...tabs(), { path: p, back: [], next: [] }]);
      I(tabs().length - 1);
      reset();
    });
  }
  function close(i) {
    if (tabs().length === 1) return;
    batch(() => {
      T(tabs().filter((_, j) => i !== j));
      I(Math.max(0, tab() - (i <= tab() ? 1 : 0)));
      reset();
    });
  }
  const parent = (p) =>
    p.replace(/\\[^\\]+\\?$/, "").replace(/^([a-z]):$/i, "$1:\\");
  function open(r = focus()) {
    if (!r) return;
    if(tracking()&&global()&&q().trim())remember([q().trim(),...recent().filter(x=>x!==q().trim())].slice(0,8))
    if (r.dir) go(r.path);
    else invoke("action", { op: "open", path: r.path }).catch(E);
  }
  function pin() {
    const p = path();
    save(pins().includes(p) ? pins().filter((x) => x !== p) : [...pins(), p]);
    localStorage.pins = JSON.stringify(pins());
  }
  function search() {
    settings(false);
    G(true);
    J(peek());
    Q("");
    input.focus();
  }
  async function refresh() {
    reload();
    if (live() || loading) return;
    loading = true;
    try {
      const db = await invoke("refresh");
      if (!live()) {
        Z(db ? "SQLite" : "Профиль");
        reload();
      }
    } catch (e) {
      E(String(e));
    } finally {
      loading = false;
    }
  }
  let version = "";
  async function volumes(start = false) {
    if (waiting) return;
    waiting = true;
    try {
      const s = await invoke("volumes", { start });
      if (s) {
        if (s !== version) {
          version = s;
          Z(s.slice(s.indexOf("|") + 1));
          if (global() && q() && !edit() && !menu()) reload();
        }
        W(true);
      }
    } catch (e) {
      E(String(e));
      W(false);
      Z("Профиль");
    } finally {
      waiting = false;
    }
  }
  onMount(async () => {
    const [h] = await invoke("home");
    H(h);
    add(h);
    D(await invoke("drives"));
    refresh();
    shortcut(localStorage.shortcut);
    win.listen("launcher", search);
    win.listen("startup-error",()=>E("Windows не удалось изменить автозапуск"));
    let timer;
    const scheduled=()=>{if(live()||!auto())return;if(loading||edit()||busy()){timer=setTimeout(scheduled,1500);return}refresh()}
    win.listen("files-changed",()=>{if(live()||!auto())return;clearTimeout(timer);timer=setTimeout(scheduled,1500)});
    setInterval(() => {
      if (live()) volumes();
    }, 1000);
    win.onFocusChanged(({ payload }) => {
      if (payload && !edit()) reload();
    });
  });
  createEffect(() => {
    const dir = path(),
      query = global() ? q().trim() : null;
    rev();
    if (!dir) return;
    const id = ++seq;
    E("");
    invoke("list", { path: dir, q: query || null })
      .then(async(a) => {
        if(seq===id&&correct()&&query&&!a.length&&swap(query)!==query)a=await invoke("list",{path:dir,q:swap(query)})
        if (seq === id) {
          const old = data();
          if (
            old.length !== a.length ||
            !a.every(
              (r, i) =>
                r.path === old[i].path &&
                r.modified === old[i].modified &&
                r.bytes === old[i].bytes,
            )
          )
            R(a);
        }
      })
      .catch((e) => {
        if (seq === id) {
          R([]);
          E(String(e));
        }
      });
  });
  createEffect(() => {
    const a = rows();
    grid();
    anchor = 0;
    S(a.length ? [a[0]] : []);
    O(0);
    view.scrollTop = 0;
  });
  createEffect(() => {
    const r = focus(),
      id = ++token;
    P(null);
    if (!show() || !r || r.dir) return;
    const load = async () => {
      if (token !== id) return;
      try {
        let x = await invoke("preview", { path: r.path });
        if (token !== id) return;
        if (x?.[0] === "pdf") x = await pdfPreview(x[1]);
        if (token === id) P(x);
      } catch {
        if (token === id) P(["text", "Предпросмотр недоступен"]);
      }
    };
    setTimeout(load, 50);
  });
  function choose(i, e = {}) {
    const r = rows()[i];
    if (!r) return;
    if (e.shiftKey) {
      const a = rows().slice(Math.min(i, anchor), Math.max(i, anchor) + 1);
      S(i > anchor ? a.reverse() : a);
    } else {
      anchor = i;
      S(
        e.ctrlKey
          ? chosen().has(r.path)
            ? selected().filter((x) => x !== r)
            : [r, ...selected()]
          : [r],
      );
    }
  }
  function capture(op) {
    if (selected().length) K({ op, files: selected().map((r) => r.path) });
  }
  let dragged = [];
  function drop(e, folder) {
    e.preventDefault();
    if (!folder || !dragged.length || dragged.includes(folder)) return;
    const files = dragged;
    dragged = [];
    transfer({ files, op: "copy" }, folder);
  }
  async function transfer(c = clip(), folder = path()) {
    if (!c || busy()) return;
    F(true);
    M(null);
    try {
      await invoke("transfer", { ...c, folder });
      if (c.op === "move") K();
      refresh();
    } catch (e) {
      reload();
      setTimeout(() => E(String(e)), 0);
    } finally {
      F(false);
    }
  }
  function dialog(op) {
    if (op !== "mkdir" && !focus()) return;
    M({ op, r: focus(), folder: path(), files: selected().map((r) => r.path) });
  }
  async function submit(e) {
    e.preventDefault();
    let d = edit();
    if (d.op === "trash") return transfer({ op: "trash", files: d.files });
    if (d.op === "info") return M(null);
    try {
      await invoke("action", {
        op: d.op,
        path: d.op === "mkdir" ? d.folder : d.r.path,
        name: e.target.elements.newname.value,
      });
      M(null);
      refresh();
    } catch (e) {
      M(null);
      E(String(e));
    }
  }
  function keys(e) {
    if(prefs()){if(e.key==="Escape")settings(false);return}
    if(e.ctrlKey&&e.code==="Comma"&&!edit()){e.preventDefault();settings(true);return}
    const key = e.key,
      ctrl = e.ctrlKey,
      typing = e.target.tagName === "INPUT";
    if (edit()) {
      if (key === "Escape") M(null);
      return;
    }
    if (key === "Escape") {
      if (menu()) N(null);
      else if (address()) U(false);
      else if (q() || global()) reset();
      else win.hide();
      return;
    }
    if (ctrl && e.code === "KeyL") {
      e.preventDefault();
      U(true);
      queueMicrotask(() => addr.select());
      return;
    }
    if (ctrl && e.code === "KeyF") {
      e.preventDefault();
      input.focus();
      input.select();
      return;
    }
    if (key === "Enter" && address()) {
      go(addr.value);
      return;
    }
    if (
      ctrl &&
      e.code === "KeyC" &&
      global() &&
      focus() &&
      (!typing || e.target.selectionStart === e.target.selectionEnd)
    ) {
      e.preventDefault();
      navigator.clipboard.writeText(focus().path).catch((e) => E(String(e)));
      return;
    }
    if (key === "Enter" && focus()) {
      ctrl ? go(parent(focus().path)) : open();
      return;
    }
    if (key === "F5") {
      e.preventDefault();
      refresh();
      return;
    }
    if (key === "F2") {
      dialog("rename");
      return;
    }
    if (key === "ArrowUp" || key === "ArrowDown") {
      e.preventDefault();
      let i = Math.max(
        0,
        Math.min(
          rows().length - 1,
          rows().indexOf(focus()) + (key === "ArrowUp" ? -1 : 1),
        ),
      );
      choose(i, e);
      const y = Math.floor(i / cols()) * step();
      if (y < view.scrollTop) view.scrollTop = y;
      else if (y + step() > view.scrollTop + view.clientHeight)
        view.scrollTop = y + step() - view.clientHeight;
      return;
    }
    if (typing) return;
    if (ctrl) {
      const f = {
        KeyA: () => S(rows()),
        KeyC: () => capture("copy"),
        KeyX: () => capture("move"),
        KeyV: () => transfer(),
        KeyT: () => add(),
        KeyW: () => close(tab()),
        KeyN: () => dialog("mkdir"),
      }[e.code];
      if (f) {
        e.preventDefault();
        f();
      }
    }
    if (key === "Delete") dialog("trash");
    if (e.altKey && key === "ArrowLeft") history("back");
    if (e.altKey && key === "ArrowRight") history("next");
  }
  window.addEventListener("keydown", keys);
  const cols = () => (grid() ? 4 : 1);
  const actions = () => [
    [FolderOpen, "Открыть", () => open(), !focus()],
    [Copy, "Копировать", () => capture("copy"), !focus()],
    [Scissors, "Вырезать", () => capture("move"), !focus()],
    [ClipboardPaste, "Вставить", () => transfer(), !clip() || busy()],
    [FolderPlus, "Новая папка", () => dialog("mkdir")],
    [Pencil, "Переименовать", () => dialog("rename"), selected().length !== 1],
    [Trash2, "В корзину", () => dialog("trash"), !focus()],
    [Info, "Свойства", () => dialog("info"), !focus()],
  ];
  function Tools(p) {
    return (
      <For each={p.items}>
        {([Glyph, label, run, disabled]) => (
          <button
            disabled={disabled}
            onClick={() => {
              run();
              N(null);
              B("");
            }}
          >
            <Glyph />
            {label}
          </button>
        )}
      </For>
    );
  }
  function Place(p) {
    return (
      <button
        title={p.path}
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => drop(e, p.path)}
        classList={{ active: path() === p.path }}
        onClick={() => go(p.path)}
      >
        {p.children}
        <span>{p.name}</span>
      </button>
    );
  }
  const [widths, setWidths] = signal([162, 140, 100]);
  function resize(e, i) {
    e.stopPropagation();
    let start = e.clientX,
      w = widths()[i];
    const move = (event) =>
      setWidths(
        widths().map((x, j) =>
          i === j ? Math.max(78, Math.min(340, w + start - event.clientX)) : x,
        ),
      );
    window.addEventListener("pointermove", move);
    window.addEventListener(
      "pointerup",
      () => window.removeEventListener("pointermove", move),
      { once: true },
    );
  }
  return (
    <main
      classList={{ dark: dark() }}
      onPointerDown={(e) => {
        if (!e.target.closest(".menu")) N(null);
      }}
    >
      <header data-tauri-drag-region>
        <Folder class="gold" />
        <b>Lumen</b>
        <div class="tabs">
          <For each={tabs()}>
            {(t, i) => (
              <button
                classList={{ active: i() === tab() }}
                onClick={() => {
                  I(i());
                  reset();
                }}
              >
                <Folder class="gold" />
                <span>{title(t.path)}</span>
                <Show when={tabs().length > 1}>
                  <X
                    onClick={(e) => {
                      e.stopPropagation();
                      close(i());
                    }}
                  />
                </Show>
              </button>
            )}
          </For>
          <button title="Новая вкладка" onClick={() => add()}>
            <Plus />
          </button>
        </div>
        <button title="Настройки · Ctrl + ," onClick={()=>settings(true)}><Settings/></button>
        <button
          title="Смена темы"
          onClick={() => {
            Y(!dark());
            localStorage.theme = dark() ? "dark" : "light";
          }}
        >
          <Sun />
        </button>
        <button onClick={() => win.minimize()}>
          <Minus />
        </button>
        <button onClick={() => win.toggleMaximize()}>
          <Maximize2 />
        </button>
        <button class="exit" title="Скрыть в трей" onClick={() => win.hide()}>
          <X />
        </button>
      </header>
      <nav>
        <For each={["Файл", "Главная", "Поделиться", "Вид"]}>
          {(name) => (
            <button
              classList={{ active: ribbon() === name }}
              onClick={() => B(ribbon() === name ? "" : name)}
            >
              {name}
            </button>
          )}
        </For>
        <button
          class="drive"
          title="Запустить отдельный процесс MFT с подтверждением Windows"
          onClick={() => volumes(true)}
        >
          <Database />
          {live() ? "Индекс NTFS" : "Подключить MFT"}
        </button>
        <button onClick={() => J(!show())} classList={{ active: show() }}>
          <PanelRight />
          Просмотр
        </button>
      </nav>
      <Show when={ribbon()}>
        <div class="ribbon">
          <Tools
            items={
              ribbon() === "Главная"
                ? actions()
                : ribbon() === "Файл"
                  ? [
                      [Plus, "Новая вкладка", () => add()],
                      [Pin, "Закрепить / открепить", pin],
                      [RefreshCw, "Обновить", refresh],
                      [X, "Выйти из Lumen", () => invoke("quit")],
                    ]
                  : ribbon() === "Вид"
                    ? [
                        [List, "Таблица", () => L(false)],
                        [LayoutGrid, "Значки", () => L(true)],
                        [PanelRight, "Предпросмотр", () => J(!show())],
                        [CheckCheck, "Выделить всё", () => S(rows())],
                      ]
                    : [
                        [
                          Copy,
                          "Копировать пути",
                          () =>
                            navigator.clipboard
                              .writeText(
                                selected()
                                  .map((x) => x.path)
                                  .join("\r\n"),
                              )
                              .catch((e) => E(String(e))),
                        ],
                        [
                          FolderOpen,
                          "Показать в Проводнике",
                          () =>
                            invoke("action", {
                              op: "show",
                              path: focus().path,
                            }).catch(E),
                          !focus(),
                        ],
                      ]
            }
          />
        </div>
      </Show>
      <section>
        <button
          disabled={!current()?.back.length}
          onClick={() => history("back")}
        >
          <ArrowLeft />
        </button>
        <button
          disabled={!current()?.next.length}
          onClick={() => history("next")}
        >
          <ArrowRight />
        </button>
        <button onClick={() => go(parent(path()))}>
          <ArrowUp />
        </button>
        <div
          class="crumbs"
          ref={(el) =>
            createEffect(() => {
              path();
              address();
              queueMicrotask(() => {
                el.scrollLeft = el.scrollWidth;
              });
            })
          }
          onDblClick={() => U(true)}
          onClick={(e) => {
            if (e.target === e.currentTarget) U(true);
          }}
        >
          <Show
            when={!address()}
            fallback={
              <input
                ref={(el) => {
                  addr = el;
                  queueMicrotask(() => el.select());
                }}
                value={path()}
                onBlur={() => U(false)}
              />
            }
          >
            <Folder class="gold" />
            <For each={split()}>
              {(part, i) => (
                <>
                  <ChevronRight />
                  <button
                    onClick={() =>
                      go(
                        split()
                          .slice(0, i() + 1)
                          .join("\\") + (i() === 0 ? "\\" : ""),
                      )
                    }
                  >
                    {part}
                  </button>
                </>
              )}
            </For>
          </Show>
        </div>
        <button title="Обновить" onClick={refresh}>
          <RefreshCw />
        </button>
        <div class="search">
          <button title="Область поиска" onClick={() => G(!global())}>
            {global() ? "Индекс" : "Папка"}
          </button>
          <input
            ref={input}
            placeholder={
              global() ? "Поиск по индексу" : "Поиск: " + title(path())
            }
            value={q()}
            onInput={(e) => Q(e.target.value)}
          />
          {q() ? <X onClick={() => Q("")} /> : <Search />}
        </div>
      </section>
      <Show when={error()}>
        <div class="error" onClick={() => E("")}>
          {error()} ×
        </div>
      </Show>
      <Show when={global()&&!q()&&recent().length}><div class="ribbon"><For each={recent()}>{x=><button onClick={()=>Q(x)}>{x}</button>}</For><button onClick={()=>remember([])}>Очистить историю</button></div></Show>
      <article>
        <div class="rail">
          <h4 onClick={pin}>
            <Star />
            Быстрый доступ
            <Pin />
          </h4>
          <For
            each={[
              [Monitor, "Рабочий стол", "Desktop"],
              [Download, "Загрузки", "Downloads"],
              [FileText, "Документы", "Documents"],
              [Image, "Изображения", "Pictures"],
              [Music, "Музыка", "Music"],
              [Video, "Видео", "Videos"],
            ]}
          >
            {([Glyph, label, dir]) => (
              <Place name={label} path={home() + "\\" + dir}>
                <Glyph />
              </Place>
            )}
          </For>
          <For each={pins()}>
            {(p) => (
              <Place name={title(p)} path={p}>
                <Folder class="gold" />
              </Place>
            )}
          </For>
          <h4 onClick={() => go(home())}>
            <Monitor />
            Этот компьютер
          </h4>
          <Place name={title(home())} path={home()}>
            <House />
          </Place>
          <For each={drives()}>
            {(d) => (
              <Place name={"Локальный диск (" + d + ":)"} path={d + ":\\"}>
                <HardDrive />
              </Place>
            )}
          </For>
          <h4 onClick={search}>
            <Search />
            Поиск по индексу
          </h4>
        </div>
        <div
          class="files"
          style={{
            "--columns":
              "minmax(120px,1fr) " +
              widths()
                .map((x) => x + "px")
                .join(" "),
          }}
        >
          <Show when={!grid()}>
            <div class="head">
              <For
                each={[
                  ["name", "Имя"],
                  ["modified", "Дата изменения"],
                  ["type", "Тип"],
                  ["bytes", "Размер"],
                ]}
              >
                {([key, label], i) => (
                  <button
                    onClick={() => A([key, sort()[0] === key ? -sort()[1] : 1])}
                  >
                    {label}
                    {sort()[0] === key ? (sort()[1] === 1 ? "  ⌃" : "  ⌄") : ""}
                    <Show when={i() < 3}>
                      <i
                        onPointerDown={(e) => resize(e, i())}
                        onClick={(e) => e.stopPropagation()}
                      />
                    </Show>
                  </button>
                )}
              </For>
            </div>
          </Show>
          <div
            class="list"
            ref={view}
            tabindex="0"
            onScroll={() => O(Math.floor(view.scrollTop / step()))}
          >
            <Show when={!rows().length}>
              <p>{q() ? "Нет совпадений" : "Папка пуста"}</p>
            </Show>
            <div
              style={{
                height: Math.ceil(rows().length / cols()) * step() + "px",
              }}
            >
              <div
                classList={{ grid: grid() }}
                style={{ transform: "translateY(" + offset() * step() + "px)" }}
              >
                <For
                  each={rows().slice(
                    offset() * cols(),
                    (offset() + 100) * cols(),
                  )}
                >
                  {(r, i) => (
                    <div
                      class="row"
                      draggable={true}
                      onDragStart={(e) => {
                        dragged = chosen().has(r.path)
                          ? selected().map((x) => x.path)
                          : [r.path];
                        e.dataTransfer.effectAllowed = "copy";
                        e.dataTransfer.setData(
                          "text/plain",
                          dragged.join("\n"),
                        );
                      }}
                      onDragEnd={() => (dragged = [])}
                      onDragOver={(e) => {
                        if (r.dir) e.preventDefault();
                      }}
                      onDrop={(e) => {
                        if (r.dir) drop(e, r.path);
                      }}
                      title={r.path}
                      classList={{ selected: chosen().has(r.path) }}
                      onClick={(e) => {
                        view.focus();
                        choose(offset() * cols() + i(), e);
                      }}
                      onDblClick={() => open(r)}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        if (!chosen().has(r.path))
                          choose(offset() * cols() + i());
                        N([
                          Math.min(e.clientX, innerWidth - 210),
                          Math.min(e.clientY, innerHeight - 300),
                        ]);
                      }}
                    >
                      <div>
                        <Icon row={r} />
                        <span>{r.name}</span>
                      </div>
                      <Show when={!grid()}>
                        <span>{date(r.modified)}</span>
                        <span>{kind(r)}</span>
                        <span>{r.dir ? "" : size(r.bytes)}</span>
                      </Show>
                    </div>
                  )}
                </For>
              </div>
            </div>
          </div>
        </div>
        <Show when={show()}>
          <aside>
            <Show when={focus()} keyed>
              {(r) => (
                <>
                  <div class="visual">
                    {preview()?.[0] === "image" ? (
                      <img src={"data:image/png;base64," + preview()[1]} />
                    ) : preview()?.[0] === "text" ? (
                      <pre>{preview()[1]}</pre>
                    ) : (
                      <Icon row={r} />
                    )}
                  </div>
                  <h3>{r.name}</h3>
                  <p>
                    {kind(r)} {r.dir ? "" : size(r.bytes)}
                  </p>
                  <p>{r.path}</p>
                  <button onClick={() => open(r)}>Открыть ↗</button>
                </>
              )}
            </Show>
          </aside>
        </Show>
      </article>
      <footer>
        Элементов: {rows().length}　 Выбрано: {selected().length}　
        {busy()
          ? "Обработка…"
          : clip()
            ? "В буфере: " + clip().files.length
            : ""}
        <span>{status()}</span>
        <button onClick={() => L(false)}>
          <List />
        </button>
        <button onClick={() => L(true)}>
          <LayoutGrid />
        </button>
      </footer>
      <Show when={menu()}>
        <div
          class="menu"
          style={{ left: menu()[0] + "px", top: menu()[1] + "px" }}
        >
          <Tools items={actions()} />
        </div>
      </Show>
      <Show when={edit()} keyed>
        {(d) => (
          <div class="overlay">
            <form onSubmit={submit}>
              <h3>
                {
                  {
                    info: "Свойства",
                    rename: "Переименовать",
                    mkdir: "Создать папку",
                    trash: "Переместить в корзину?",
                  }[d.op]
                }
              </h3>
              {d.op === "info" ? (
                <p>
                  {d.r.path}
                  <br />
                  {kind(d.r)} · {d.r.bytes} байт
                  <br />
                  {date(d.r.modified)}
                </p>
              ) : d.op === "trash" ? (
                <p>
                  {d.files.slice(0, 5).join("\n")}
                  <br />
                  Всего: {d.files.length}
                </p>
              ) : (
                <input
                  required
                  name="newname"
                  ref={(el) => queueMicrotask(() => el.select())}
                  value={d.op === "mkdir" ? "Новая папка" : d.r.name}
                />
              )}
              <button type="button" onClick={() => M(null)}>
                Отмена
              </button>
              <button class="confirm">
                {d.op === "trash" ? "В корзину" : "ОК"}
              </button>
            </form>
          </div>
        )}
      </Show>
      <Show when={prefs()}><div class="overlay" onClick={e=>{if(e.target===e.currentTarget)settings(false)}}>
      <div class="preferences" role="dialog" aria-label="Настройки">
      <header><Settings/><b>Настройки</b><button title="Закрыть" onClick={()=>settings(false)}><X/></button></header>
      <label>Поиск по индексу<select value={combo()} onChange={e=>shortcut(e.currentTarget.value)}>
      <For each={[...new Set([combo(),"Alt+Space","Ctrl+Alt+Space","Ctrl+Shift+Space","Ctrl+Alt+L"])]}>{s=><option value={s} selected={combo()===s}>{s||"Не назначено"}</option>}</For></select></label>
      <Show when={warning()}><p>{warning()}</p></Show>
      <For each={[["Тёмная тема",dark,Y,"theme"],["Проверять другую раскладку",correct,correctLayout,"correct"],["Показывать превью при поиске",peek,peekSearch,"peek"],["Обновлять индекс профиля автоматически",auto,autoRefresh,"auto"],["Запоминать поисковые запросы",tracking,track,"track"]]}>{([label,value,set,key])=><label>{label}<input type="checkbox" checked={value()} onChange={e=>{const v=e.currentTarget.checked;set(v);localStorage[key]=key==="theme"?(v?"dark":"light"):(v?"on":"off");if(key==="track"&&!v)remember([]);if(key==="auto"&&v)refresh();if(key==="correct")reload()}}/></label>}</For>
      <button disabled={!recent().length} onClick={()=>remember([])}>Очистить историю ({recent().length})</button>
      <p>Автозапуск настраивается правой кнопкой по значку Lumen в трее. Изменения сохраняются на этом компьютере.</p>
      <footer>Lumen 0.3.1 · Windows x64<button class="confirm" onClick={()=>settings(false)}>Готово</button></footer></div></div></Show>
    </main>
  );
}
render(App, document.getElementById("root"));
