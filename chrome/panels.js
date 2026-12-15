(() => {
  const overlay = document.getElementById("panel-overlay");
  const modal = document.getElementById("panel-modal");
  const privateBanner = document.getElementById("private-banner");
  const splitBar = document.getElementById("split-bar");
  const btnBookmark = document.getElementById("btn-bookmark");

  let sendFn = () => {};
  let getActiveUrl = () => "";
  let getActiveTitle = () => "";
  let closeAllFn = () => {};
  let currentPanel = null;
  let settingsSection = "general";
  let selectedFolderId = null;
  let activeQrData = null;

  const state = {
    history: [],
    historySelected: new Set(),
    data: null,
    dataForm: null,
    dataSiteQuery: "",
    dataConfirm: null,
    historyQuery: "",
    historyRange: "all",
    archived: { items: [], total: 0 },
    archivedQuery: "",
    profiles: { list: [], supported: true },
    profileForm: null,
    closeTabs: null,
    profileDelete: null,
    bookmarkStatus: { url: "", bookmarked: false, bookmark: null, folders: [] },
    bookmarksData: { folders: [], bookmarks: [] },
    bookmarksQuery: "",
    downloads: [],
    siteInfo: null,
    sites: null,
    siteDetail: null,
    settingsState: null,
    permissionPrompt: null,
    sourceViewer: null,
    execPrompt: null,
    splitState: { active: false, ratio_pct: 50, focused_pane: 1 },
    onboardingStep: 1,
    showPolicy: false,
    showLicenses: false,
    licenses: "",
    importState: null,
    importHistory: false,
    onboardingSource: "chrome",
    importSources: [],
    importCurrent: "",
    importRoom: 0,
    passwords: null,
    passwordSearch: "",
    passwordOffer: null,
    passwordAccounts: null,
    passwordEdit: null,
  };

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function svgIcon(paths, size = 16) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("width", String(size));
    svg.setAttribute("height", String(size));
    svg.setAttribute("aria-hidden", "true");
    for (const d of paths) {
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    return svg;
  }

  function formatDayGroup(epochMs) {
    const d = new Date(epochMs);
    const now = new Date();
    const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const startYesterday = startToday - 86_400_000;
    if (epochMs >= startToday) return "Today";
    if (epochMs >= startYesterday) return "Yesterday";
    return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
  }

  function formatBytes(n) {
    if (typeof n !== "number" || n < 0) return "";
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / 1048576).toFixed(1)} MB`;
  }

  // The task manager refreshes every two seconds while it is open, and only then.
  let taskTimer = null;
  function stopTaskTimer() {
    if (taskTimer !== null) clearInterval(taskTimer);
    taskTimer = null;
  }

  function renderTaskManager() {
    const col = pageShell("Task manager", null);
    const stats = state.taskStats;
    if (!stats) {
      col.appendChild(el("div", "settings-sub", "Reading memory use…"));
      return;
    }
    const known = new Map();
    for (const r of stats.rows) if (r.memory_bytes !== null) known.set(r.shared ? `m${r.memory_bytes}` : `t${r.tab}`, r.memory_bytes);
    const total = Array.from(known.values()).reduce((a, b) => a + b, 0);
    const parts = [`${stats.total_tabs} tabs`];
    if (known.size) parts.push(`${formatBytes(total)} used by pages`);
    parts.push(`${stats.sleeping} sleeping`);
    col.appendChild(el("div", "settings-sub", parts.join(" · ")));

    const awake = addSection(col, "Active");
    for (const r of [...stats.rows].sort((a, b) => (b.memory_bytes || 0) - (a.memory_bytes || 0))) {
      const facts = [r.memory_bytes === null ? "Memory not available" : formatBytes(r.memory_bytes)];
      if (r.cpu_pct !== null) facts.push(`CPU ${r.cpu_pct}%`);
      if (r.shared) facts.push("shared with another tab");
      if (r.kept_awake) facts.push("kept awake");
      const control = r.active
        ? el("span", "setting-value", "On screen")
        : mkButton("Sleep", "ghost", () => {
            sendFn("task_sleep", { tab: r.tab });
            setTimeout(() => sendFn("task_stats_query", {}), 300);
          }, `Sleep ${r.title}`);
      awake.appendChild(mkRow(r.title, facts.join(" · "), control));
    }
    if (stats.sleeping) {
      const asleep = addSection(col, "Sleeping");
      asleep.appendChild(mkRow(
        `${stats.sleeping} ${stats.sleeping === 1 ? "tab" : "tabs"}`,
        "Using almost no memory until opened.",
        mkButton("Wake all", "ghost", () => {
          sendFn("task_wake_all", {});
          setTimeout(() => sendFn("task_stats_query", {}), 300);
        }),
      ));
    }
  }

  function openPanel(name, section) {
    stopTaskTimer();
    closeDialog();
    if (currentPanel === "permission_prompt" && name !== "permission_prompt") answerPermission("ask");
    currentPanel = name;
    if (name === "task_manager") {
      state.taskStats = null;
      sendFn("task_stats_query", {});
      taskTimer = setInterval(() => {
        if (currentPanel === "task_manager" && !overlay.hidden) sendFn("task_stats_query", {});
        else stopTaskTimer();
      }, 2000);
    }
    if (name === "settings") settingsQuery = "";
    if (section === "profiles_new") {
      settingsSection = "profiles";
      state.profileForm = { name: "", copy: false };
    } else if (section && name === "settings") {
      settingsSection = section;
    }
    if (name === "onboarding") {
      state.onboardingStep = 1;
      state.importState = null;
    }
    if (name === "history") {
      state.historyQuery = "";
      state.historyRange = "all";
      state.historySelected.clear();
    }
    if (name === "clear_data") {
      state.data = null;
      state.dataForm = { range: "week", history: true, cookies: true, cache: true, passwords: false };
      state.dataSiteQuery = "";
      state.dataConfirm = null;
      sendFn("data_overview_query", {});
    }
    if (name === "archived_tabs") state.archivedQuery = "";
    if (name === "passwords") {
      state.passwords = null;
      state.passwordSearch = "";
      sendFn("passwords_query", {});
    }
    if (name === "password_save") state.passwordOffer = null;
    if (name === "password_fill") state.passwordAccounts = null;
    if (name === "bookmarks") state.bookmarksQuery = "";
    modal.className = `panel-modal panel-size-${panelSizeClass(name)}`;
    modal.setAttribute("role", "dialog");
    overlay.className = `overlay-scrim ${panelLayoutClass(name, section)}`.trim();
    overlay.hidden = false;
    renderCurrentPanel();
    if (name === "history") sendFn("history_query", { query: "" });
    if (name === "archived_tabs") sendFn("archived_tabs_query", { query: "" });
    if (name === "bookmarks") sendFn("bookmarks_query", { folder_id: selectedFolderId, query: "" });
    if (name === "downloads") sendFn("downloads_query", {});
    if (name === "profile_menu") sendFn("profiles_query", {});
    if (name === "site_info") sendFn("site_info_query", {});
    if (name === "settings") sendFn("settings_query", {});
    if (name === "onboarding" || name === "bookmarks") sendFn("import_sources_query", {});
    if (name === "settings" && settingsSection === "profiles") sendFn("profiles_query", {});
    if (name === "settings" && settingsSection === "sites") sendFn("sites_query", {});
    if (name === "settings" && settingsSection === "import") sendFn("import_sources_query", {});
    if (name === "share") sendFn("share_action", { service: "qr" });
  }

  // Settings is a full-window page (Figma "Settings / *"); History, Bookmarks and Archived tabs are pages in
  // the content area next to the sidebar (Figma "History"); everything else stays a modal or popover.
  // Popovers hang under the toolbar control that opens them; only dialogs without one are centred.
  function panelLayoutClass(name, section) {
    if (name === "settings") return "is-full";
    if (name === "onboarding") return "is-onb";
    if (name === "history" || name === "clear_data" || name === "bookmarks" || name === "archived_tabs" || name === "task_manager" || name === "passwords") return "is-page";
    if (name === "downloads") {
      const fromToolbar = section === "toolbar" || document.body.dataset.sidebar === "collapsed";
      return fromToolbar ? "is-pop is-pop-downloads" : "is-popover-bl";
    }
    if (name === "site_info" || name === "permission_prompt") return "is-pop is-pop-lock";
    if (name === "add_bookmark") return "is-pop is-pop-bookmark";
    if (name === "share") return "is-pop is-pop-share";
    if (name === "page_actions") return "is-pop is-pop-more";
    if (name === "profile_menu") return "is-popover-tr";
    return "";
  }

  function panelSizeClass(name) {
    if (name === "settings" || name === "bookmarks" || name === "history" || name === "clear_data" || name === "archived_tabs" || name === "task_manager" || name === "passwords" || name === "view_source") {
      return "wide";
    }
    if (name === "onboarding") return "medium";
    return "compact";
  }

  function closePanel() {
    stopTaskTimer();
    closeDialog();
    state.passwordEdit = null;
    if (currentPanel === "permission_prompt") answerPermission("ask");
    // Dismissing the save offer any other way means "Not now".
    if (currentPanel === "password_save" && state.passwordOffer) {
      state.passwordOffer = null;
      sendFn("password_save_decide", { choice: "not_now" });
    }
    if (!overlay.hidden) {
      overlay.hidden = true;
      modal.replaceChildren();
      currentPanel = null;
      return true;
    }
    return false;
  }

  function headerRow(titleText, extraNode) {
    const head = el("div", "panel-header");
    head.appendChild(el("h2", "panel-title", titleText));
    const right = el("div", "panel-header-actions");
    if (extraNode) right.appendChild(extraNode);
    const closeBtn = el("button", "icon-btn", null);
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", "Close panel");
    closeBtn.appendChild(svgIcon(["M18 6 6 18M6 6l12 12"]));
    closeBtn.addEventListener("click", closeAllFn);
    right.appendChild(closeBtn);
    head.appendChild(right);
    return head;
  }

  /** Folders as they nest: each followed by what is inside it, with how deep it sits. */
  function folderOrder(folders) {
    const out = [];
    const walk = (parent, depth) => {
      for (const folder of folders.filter((f) => (f.parent_id ?? null) === parent)) {
        out.push({ folder, depth });
        walk(folder.id, depth + 1);
      }
    };
    walk(null, 0);
    return out;
  }

  function renderAddBookmark() {
    const bs = state.bookmarkStatus;
    const url = (bs.bookmark && bs.bookmark.url) || getActiveUrl();
    const curTitle = (bs.bookmark && bs.bookmark.title) || getActiveTitle() || url;
    modal.appendChild(headerRow(bs.bookmarked ? "Edit bookmark" : "Add bookmark"));

    const form = el("form", "panel-form");
    const lTitle = el("label", "field-label", "Name");
    const iTitle = el("input", "panel-input");
    iTitle.value = curTitle;
    lTitle.appendChild(iTitle);

    const lFolder = el("label", "field-label", "Folder");
    const sel = el("select", "panel-input");
    const chosen = bs.bookmark ? bs.bookmark.folder_id : bs.last_folder;
    for (const { folder, depth } of folderOrder(bs.folders || [])) {
      const opt = el("option", null, "\u00a0\u00a0".repeat(depth) + folder.name);
      opt.value = String(folder.id);
      if (chosen === folder.id) opt.selected = true;
      sel.appendChild(opt);
    }
    lFolder.appendChild(sel);

    const NEW_FOLDER = "__new__";
    const newOpt = el("option", null, "New folder\u2026");
    newOpt.value = NEW_FOLDER;
    sel.appendChild(newOpt);
    const lNewFolder = el("label", "field-label", "New folder name");
    const iNewFolder = el("input", "panel-input");
    iNewFolder.placeholder = "Folder name";
    lNewFolder.appendChild(iNewFolder);
    lNewFolder.hidden = true;
    sel.addEventListener("change", () => {
      lNewFolder.hidden = sel.value !== NEW_FOLDER;
      if (!lNewFolder.hidden) iNewFolder.focus();
    });

    const actions = el("div", "panel-actions");
    if (bs.bookmarked) {
      const rmBtn = el("button", "panel-btn danger", "Remove");
      rmBtn.type = "button";
      rmBtn.addEventListener("click", () => {
        sendFn("bookmark_remove", { id: bs.bookmark ? bs.bookmark.id : null, url });
        closeAllFn();
      });
      actions.appendChild(rmBtn);
    }
    const cancelBtn = el("button", "panel-btn ghost", "Cancel");
    cancelBtn.type = "button";
    cancelBtn.addEventListener("click", closeAllFn);
    const saveBtn = el("button", "panel-btn primary", "Save");
    saveBtn.type = "submit";
    iTitle.addEventListener("input", () => {
      saveBtn.disabled = iTitle.value.trim().length === 0;
    });
    actions.append(cancelBtn, saveBtn);

    form.append(lTitle, lFolder, lNewFolder, actions);
    form.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const title = iTitle.value.trim();
      if (!title) return;
      const creating = sel.value === NEW_FOLDER;
      const folderId = sel.value && !creating ? Number(sel.value) : null;
      const newFolder = creating ? iNewFolder.value.trim() || null : null;
      sendFn("bookmark_save", { title, url, folder_id: folderId, new_folder: newFolder });
      closeAllFn();
    });
    modal.appendChild(form);
    setTimeout(() => {
      iTitle.focus();
      iTitle.select();
    }, 0);
  }

  // Pages in the content area (Figma "History", "Bookmarks"): one 720 px column with a header, a search field
  // and grouped rows. The sidebar stays visible next to them.
  const GLOBE_ICON = [
    "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z",
    "M2 12h20",
    "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20z",
  ];
  const HISTORY_RANGES = [
    ["all", "All time"],
    ["today", "Today"],
    ["week", "Last 7 days"],
    ["month", "Last 30 days"],
  ];

  function pageShell(titleText, rightNode) {
    const scroll = el("div", "page-scroll");
    scroll.dataset.panel = currentPanel;
    const col = el("div", "page-column");
    const head = el("div", "page-header");
    head.appendChild(el("h2", "settings-title", titleText));
    if (rightNode) head.appendChild(rightNode);
    col.appendChild(head);
    scroll.appendChild(col);
    const closeBtn = el("button", "icon-btn settings-close", null);
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", "Close panel");
    closeBtn.appendChild(svgIcon(["M18 6 6 18M6 6l12 12"]));
    closeBtn.addEventListener("click", closeAllFn);
    modal.append(scroll, closeBtn);
    return col;
  }

  function pageSearch(placeholder, value, label, onInput) {
    const wrap = el("label", "page-search");
    const input = el("input", null);
    input.type = "text";
    input.placeholder = placeholder;
    input.value = value;
    input.spellcheck = false;
    input.setAttribute("aria-label", label);
    input.addEventListener("input", () => onInput(input.value));
    wrap.append(svgIcon(["m21 21-4.34-4.34", "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16"]), input);
    return { wrap, input };
  }

  function hostOf(url) {
    try {
      return new URL(url).host;
    } catch (_err) {
      return url;
    }
  }

  function groupLabel(epochMs) {
    const d = new Date(epochMs);
    const rel = formatDayGroup(epochMs);
    if (rel === "Today" || rel === "Yesterday") {
      return `${rel} — ${d.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" })}`;
    }
    return d.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric", year: "numeric" });
  }

  function inHistoryRange(epochMs) {
    const now = new Date();
    const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    if (state.historyRange === "today") return epochMs >= startToday;
    if (state.historyRange === "week") return epochMs >= now.getTime() - 7 * 86_400_000;
    if (state.historyRange === "month") return epochMs >= now.getTime() - 30 * 86_400_000;
    return true;
  }

  function renderHistoryRows(list) {
    if (!list) return;
    list.replaceChildren();
    const items = state.history.filter((item) => inHistoryRange(item.visited_at));
    if (items.length === 0) {
      list.appendChild(el("div", "panel-empty", "No matching history"));
      return;
    }
    let lastGroup = null;
    let card = null;
    for (const item of items) {
      const grp = formatDayGroup(item.visited_at);
      if (grp !== lastGroup) {
        lastGroup = grp;
        const group = el("div", "page-group");
        group.appendChild(el("div", "page-group-label", groupLabel(item.visited_at)));
        card = el("div", "page-card");
        group.appendChild(card);
        list.appendChild(group);
      }
      const row = el("div", "panel-list-row page-row");
      const main = el("button", "panel-list-main page-row-main", null);
      main.type = "button";
      const time = new Date(item.visited_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
      main.append(
        svgIcon(GLOBE_ICON),
        el("span", "panel-row-title", item.title || item.url),
        el("span", "page-row-host", hostOf(item.url)),
        el("span", "page-row-time", time),
      );
      main.addEventListener("click", () => {
        sendFn("navigate", { input: item.url });
        closeAllFn();
      });
      const pick = el("input", "page-row-pick");
      pick.type = "checkbox";
      pick.checked = state.historySelected.has(item.id);
      pick.setAttribute("aria-label", `Select ${item.title || item.url}`);
      pick.addEventListener("change", () => {
        if (pick.checked) state.historySelected.add(item.id);
        else state.historySelected.delete(item.id);
        renderSelection();
      });
      const open = el("button", "icon-btn sm page-row-action", null);
      open.type = "button";
      open.title = "Open in new tab";
      open.setAttribute("aria-label", `Open ${item.title || item.url} in a new tab`);
      open.appendChild(svgIcon(["M15 3h6v6", "M10 14 21 3", "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"]));
      open.addEventListener("click", () => sendFn("tab_new", { url: item.url }));
      const del = el("button", "icon-btn sm page-row-action", null);
      del.type = "button";
      del.setAttribute("aria-label", `Remove ${item.title || item.url} from history`);
      del.appendChild(svgIcon(["M18 6 6 18M6 6l12 12"]));
      del.addEventListener("click", () => {
        sendFn("history_delete", { id: item.id });
        sendFn("history_query", { query: state.historyQuery });
      });
      row.append(pick, main, open, del);
      card.appendChild(row);
    }
  }

  /** The bar above the list while history rows are chosen. */
  function renderSelection() {
    const bar = document.getElementById("history-selection");
    if (!bar) return;
    const count = state.historySelected.size;
    bar.hidden = count === 0;
    bar.parentElement.classList.toggle("choosing", count > 0);
    bar.replaceChildren(
      el("span", "data-title", `${count} selected`),
      mkButton("Cancel", "ghost", () => {
        state.historySelected.clear();
        renderCurrentPanel();
      }),
      mkButton("Remove", "ghost", () => {
        for (const id of state.historySelected) sendFn("history_delete", { id });
        state.historySelected.clear();
        renderSelection();
        // The search stays applied to what is left.
        sendFn("history_query", { query: state.historyQuery });
      }),
    );
  }

  function renderHistory() {
    const clearBtn = el("button", "panel-btn ghost page-action", null);
    clearBtn.type = "button";
    clearBtn.append(
      svgIcon(["M3 6h18", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6", "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"], 14),
      el("span", null, "Clear browsing data…"),
    );
    clearBtn.addEventListener("click", () => sendFn("open_panel", { panel: "clear_data" }));
    const col = pageShell("History", clearBtn);

    const { wrap, input } = pageSearch("Search history", state.historyQuery, "Search history", (value) => {
      state.historyQuery = value;
      sendFn("history_query", { query: value });
    });
    col.appendChild(wrap);

    const chips = el("div", "page-chips");
    chips.setAttribute("role", "radiogroup");
    chips.setAttribute("aria-label", "History range");
    for (const [id, label] of HISTORY_RANGES) {
      const chip = el("button", `page-chip${state.historyRange === id ? " active" : ""}`, label);
      chip.type = "button";
      chip.setAttribute("role", "radio");
      chip.setAttribute("aria-checked", state.historyRange === id ? "true" : "false");
      chip.addEventListener("click", () => {
        state.historyRange = id;
        renderCurrentPanel();
      });
      chips.appendChild(chip);
    }
    col.appendChild(chips);

    const selection = el("div", "data-confirm");
    selection.id = "history-selection";
    col.appendChild(selection);

    const list = el("div", "page-groups");
    list.id = "history-rows";
    renderHistoryRows(list);
    col.appendChild(list);
    renderSelection();
    setTimeout(() => input.focus(), 0);
  }

  // ---- Profile chip and switcher in the sidebar footer (T-309) ----
  // U-24: eight colors and sixteen icons a profile can choose. Profiles that chose nothing keep the color
  // picked from their id among the first six, as before.
  const PROFILE_COLORS = ["#f4f4f5", "#9aa8ff", "#e7c58a", "#8fd3b6", "#e59ab5", "#a3d2f0", "#f2a65a", "#c4a7f5"];
  const PROFILE_ICONS = {
    person: ["M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2", "M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0"],
    briefcase: ["M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16", "M4 6h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z"],
    home: ["M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8", "M3 10a2 2 0 0 1 .7-1.53l7-6a2 2 0 0 1 2.6 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"],
    code: ["m16 18 6-6-6-6", "m8 6-6 6 6 6"],
    terminal: ["m4 17 6-6-6-6", "M12 19h8"],
    book: ["M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20"],
    music: ["M9 18V5l12-2v13", "M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0", "M21 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0"],
    game: ["M6 12h4", "M8 10v4", "M15 13h.01", "M18 11h.01", "M17.32 5H6.68a4 4 0 0 0-3.98 3.59l-.69 6.1A3 3 0 0 0 7 17l1.5-1.5a2 2 0 0 1 1.41-.59h4.18a2 2 0 0 1 1.41.59L17 17a3 3 0 0 0 4.96-2.31l-.68-6.1A4 4 0 0 0 17.32 5z"],
    heart: ["M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"],
    star: ["M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z"],
    coffee: ["M10 2v2", "M14 2v2", "M6 2v2", "M16 8a1 1 0 0 1 1 1v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1h14a4 4 0 1 1 0 8h-1"],
    globe: ["M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z", "M2 12h20", "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20Z"],
    flask: ["M10 2v7.31", "M14 9.3V2", "M8.5 2h7", "M14 9.3a6.5 6.5 0 1 1-4 0"],
    leaf: ["M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10Z", "M2 21c0-3 1.85-5.36 5.08-6C9.5 14.52 12 13 13 12"],
    camera: ["M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z", "M15 13a3 3 0 1 1-6 0 3 3 0 0 1 6 0"],
    palette: ["M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z", "M13.5 7.5h.01", "M17.5 10.5h.01", "M8.5 7.5h.01", "M6.5 12.5h.01"],
  };
  const SVG_NS = "http://www.w3.org/2000/svg";

  function profileColor(p) {
    if (p.color !== null && p.color !== undefined && PROFILE_COLORS[p.color]) return PROFILE_COLORS[p.color];
    if (p.is_default) return PROFILE_COLORS[0];
    let h = 0;
    for (const c of p.id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
    return PROFILE_COLORS[1 + (h % 5)];
  }

  function profileAvatar(p, large) {
    const icon = PROFILE_ICONS[p.icon];
    const a = el("span", `profile-avatar${large ? " large" : ""}`, icon ? null : (p.name.trim()[0] || "?").toUpperCase());
    if (icon) a.appendChild(svgIcon(icon));
    a.style.background = profileColor(p);
    a.setAttribute("aria-hidden", "true");
    return a;
  }

  // The icon and color picker of the New profile dialog and Settings > Profiles (U-24).
  function profileAppearancePicker(look, name, onChange) {
    const wrap = el("div", "profile-picker");
    const icons = el("div", "profile-picker-icons");
    icons.setAttribute("role", "radiogroup");
    icons.setAttribute("aria-label", "Profile icon");
    const colors = el("div", "profile-picker-colors");
    colors.setAttribute("role", "radiogroup");
    colors.setAttribute("aria-label", "Profile color");
    const draw = () => {
      icons.replaceChildren();
      colors.replaceChildren();
      for (const id of ["letter", ...Object.keys(PROFILE_ICONS)]) {
        const b = el("button", `profile-pick${look.icon === id ? " active" : ""}`, null);
        b.type = "button";
        b.setAttribute("role", "radio");
        b.setAttribute("aria-checked", String(look.icon === id));
        b.setAttribute("aria-label", id === "letter" ? "First letter of the name" : id);
        b.title = id === "letter" ? "First letter" : id[0].toUpperCase() + id.slice(1);
        b.appendChild(profileAvatar({ id: "", name: name() || "A", icon: id, color: look.color }, true));
        b.addEventListener("click", () => {
          look.icon = id;
          draw();
          onChange();
        });
        icons.appendChild(b);
      }
      PROFILE_COLORS.forEach((color, i) => {
        const b = el("button", `profile-swatch${look.color === i ? " active" : ""}`, null);
        b.type = "button";
        b.style.background = color;
        b.setAttribute("role", "radio");
        b.setAttribute("aria-checked", String(look.color === i));
        b.setAttribute("aria-label", `Color ${i + 1}`);
        b.addEventListener("click", () => {
          look.color = i;
          draw();
          onChange();
        });
        colors.appendChild(b);
      });
    };
    draw();
    wrap.append(icons, colors);
    return { wrap, redraw: draw };
  }

  function freeProfileColor() {
    const used = new Set(state.profiles.list.map((p) => p.color).filter((c) => c !== null && c !== undefined));
    for (let i = 0; i < PROFILE_COLORS.length; i += 1) if (!used.has(i)) return i;
    return state.profiles.list.length % PROFILE_COLORS.length;
  }

  function showProfileAppearanceDialog(p) {
    const look = { icon: p.icon || "letter", color: p.color ?? PROFILE_COLORS.indexOf(profileColor(p)) };
    const preview = el("div", "profile-picker-preview");
    const drawPreview = () => preview.replaceChildren(profileAvatar({ ...p, icon: look.icon, color: look.color }, true), el("span", null, p.name));
    drawPreview();
    const picker = profileAppearancePicker(look, () => p.name, drawPreview);
    const body = el("div", "dlg-body");
    body.append(preview, picker.wrap);
    const dlg = showDialog({
      title: "Profile icon",
      note: "Shown on the profile chip, in the profile menu and here.",
      body,
      actions: [
        mkButton("Cancel", "secondary", () => dlg.cancel()),
        mkButton("Save", "primary", () => {
          sendFn("profile_appearance_set", { id: p.id, icon: look.icon, color: look.color });
          closeDialog();
        }),
      ],
    });
  }

  function profilePopoverOpen() {
    const pop = document.getElementById("profile-popover");
    return Boolean(pop) && !pop.hidden;
  }

  function closeProfilePopover(restoreFocus) {
    const pop = document.getElementById("profile-popover");
    const chip = document.getElementById("btn-profile");
    if (!pop || pop.hidden) return;
    pop.hidden = true;
    if (window.LetheSidebarRoom) window.LetheSidebarRoom.release();
    if (chip) {
      chip.setAttribute("aria-expanded", "false");
      if (restoreFocus) chip.focus();
    }
  }

  function renderProfileChip() {
    const chip = document.getElementById("btn-profile");
    if (!chip) return;
    const active = state.profiles.list.find((p) => p.is_active);
    if (!active) {
      chip.hidden = true;
      return;
    }
    chip.hidden = false;
    chip.title = `Profile: ${active.name}. Click to switch`;
    chip.setAttribute("aria-label", `Profile ${active.name}, switch profile`);
    const chev = svgIcon(["M7 9l5-5 5 5", "M7 15l5 5 5-5"]);
    chip.replaceChildren(profileAvatar(active, false), el("span", "profile-chip-name", active.name), chev);
    if (profilePopoverOpen()) renderProfilePopover();
  }

  function renderProfilePopover() {
    const pop = document.getElementById("profile-popover");
    if (!pop) return;
    pop.replaceChildren(...buildProfileRows(() => closeProfilePopover(false)));
  }

  // Rows shared by the sidebar popover and the "profile_menu" panel (Figma "Overlay / Profile Switcher").
  function buildProfileRows(done) {
    const { list, supported } = state.profiles;
    const rows = [el("div", "profile-popover-head", "Profiles")];
    for (const p of list) {
      const row = el("button", `profile-item profile-row${p.is_active ? " active" : ""}`);
      row.type = "button";
      row.setAttribute("role", "menuitemradio");
      row.setAttribute("aria-checked", p.is_active ? "true" : "false");
      row.append(profileAvatar(p, true), el("span", "profile-item-name", p.name));
      if (p.is_active) row.appendChild(svgIcon(["M20 6 9 17l-5-5"]));
      if (!supported && !p.is_default) {
        row.disabled = true;
        row.title = "Separate profiles need macOS 14 or later";
      }
      row.addEventListener("click", () => {
        done();
        if (!p.is_active) sendFn("profile_switch", { id: p.id });
      });
      rows.push(row);
    }
    rows.push(el("div", "profile-popover-sep"));
    const actions = [
      ["New profile\u2026", ["M12 5v14", "M5 12h14"], "profiles_new", supported],
      ["Manage profiles\u2026", ["M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z", "M4 12h2M18 12h2M12 4v2M12 18v2"], "profiles", true],
    ];
    for (const [label, icon, section, enabled] of actions) {
      const b = el("button", "profile-item");
      b.type = "button";
      b.setAttribute("role", "menuitem");
      b.append(svgIcon(icon), el("span", "profile-item-name", label));
      b.disabled = !enabled;
      b.addEventListener("click", () => {
        done();
        sendFn("open_panel", { panel: "settings", section });
      });
      rows.push(b);
    }
    rows.push(el("div", "profile-popover-sep"));
    rows.push(el("div", "profile-popover-note", "Switching restarts Lethe and reopens that profile\u2019s tabs."));
    return rows;
  }

  function renderProfileMenuPanel() {
    modal.classList.add("profile-popover", "in-panel");
    modal.setAttribute("role", "menu");
    modal.append(...buildProfileRows(closeAllFn));
    const first = modal.querySelector(".profile-item:not(:disabled)");
    if (first) first.focus();
  }

  function toggleProfilePopover() {
    const pop = document.getElementById("profile-popover");
    const chip = document.getElementById("btn-profile");
    if (!pop || !chip) return;
    if (!pop.hidden) {
      closeProfilePopover(true);
      return;
    }
    renderProfilePopover();
    pop.hidden = false;
    if (window.LetheSidebarRoom) window.LetheSidebarRoom.need();
    chip.setAttribute("aria-expanded", "true");
    sendFn("profiles_query", {});
    const first = pop.querySelector(".profile-item:not(:disabled)");
    if (first) first.focus();
  }

  function initProfileChip() {
    const chip = document.getElementById("btn-profile");
    if (!chip) return;
    chip.addEventListener("click", (ev) => {
      ev.stopPropagation();
      toggleProfilePopover();
    });
    document.addEventListener("click", (ev) => {
      if (!profilePopoverOpen()) return;
      const pop = document.getElementById("profile-popover");
      if (!pop.contains(ev.target) && !chip.contains(ev.target)) closeProfilePopover(false);
    });
    document.addEventListener("keydown", (ev) => {
      if (!profilePopoverOpen()) return;
      const pop = document.getElementById("profile-popover");
      if (ev.key === "Escape") {
        ev.preventDefault();
        closeProfilePopover(true);
      } else if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
        const items = [...pop.querySelectorAll(".profile-item:not(:disabled)")];
        if (!items.length) return;
        ev.preventDefault();
        const at = items.indexOf(document.activeElement);
        const next = ev.key === "ArrowDown" ? (at + 1) % items.length : (at <= 0 ? items.length - 1 : at - 1);
        items[next].focus();
      }
    });
    window.addEventListener("blur", () => closeProfilePopover(false));
    renderProfileChip();
  }

  // Settings follows Figma "Settings / *": a page of a header, uppercase section labels and cards of rows.
  const NAV_ICONS = {
    general: [
      "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
      "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0",
    ],
    appearance: [
      "M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z",
      "M13.5 7.5h.01", "M17.5 10.5h.01", "M8.5 7.5h.01", "M6.5 12.5h.01",
    ],
    privacy: ["M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"],
    search: ["m21 21-4.34-4.34", "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16"],
    sidebar: ["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M9 3v18"],
    performance: ["M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"],
    shortcuts: ["M10 8h.01", "M12 12h.01", "M14 8h.01", "M16 12h.01", "M18 8h.01", "M6 8h.01", "M7 16h10", "M8 12h.01", "M2 6a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"],
    downloads: ["M12 15V3", "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4", "m7 10 5 5 5-5"],
    profiles: ["M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2", "M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0"],
    import: ["M12 3v12", "m8 11 4 4 4-4", "M8 5H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2"],
    sites: ["M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z", "M2 12h20", "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20Z"],
    passwords: ["M2.59 17.41A2 2 0 0 0 2 18.83V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.17a2 2 0 0 0 1.42-.59l.81-.81a6.5 6.5 0 1 0-4.17-4.17z", "M16.5 7.5h.01"],
    extensions: [
      "M3 5a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
      "M14 5a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2h-3a2 2 0 0 1-2-2z",
      "M3 16a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
      "M14 16a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2h-3a2 2 0 0 1-2-2z",
    ],
    about: ["M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z", "M12 16v-4", "M12 8h.01"],
  };

  function settingsHeader(title, sub) {
    const head = el("div", "settings-header");
    head.append(el("h2", "settings-title", title));
    if (sub) head.append(el("div", "settings-sub", sub));
    return head;
  }

  // Adds an uppercase label and a card to `col`; returns the card.
  function addSection(col, label) {
    const wrap = el("section", "settings-section");
    if (label) wrap.appendChild(el("div", "panel-group-label", label));
    const card = el("div", "setting-card");
    wrap.appendChild(card);
    col.appendChild(wrap);
    return card;
  }

  function mkRow(title, hint, control) {
    const row = el("div", "setting-row");
    const text = el("div", "setting-row-text");
    text.appendChild(el("div", "setting-row-title", title));
    if (hint) text.appendChild(el("div", "setting-row-hint", hint));
    row.appendChild(text);
    if (control) row.appendChild(control);
    return row;
  }

  function mkSwitch(checked, onChange, disabled, label) {
    const inp = document.createElement("input");
    inp.type = "checkbox";
    inp.className = "panel-switch";
    inp.setAttribute("role", "switch");
    if (label) inp.setAttribute("aria-label", label);
    inp.checked = Boolean(checked);
    inp.disabled = Boolean(disabled);
    inp.addEventListener("change", () => onChange(inp.checked));
    return inp;
  }

  function mkSelect(options, value, onChange, label) {
    const sel = el("select", "panel-input compact setting-select");
    if (label) sel.setAttribute("aria-label", label);
    for (const [v, l] of options) {
      const o = el("option", null, l);
      o.value = String(v);
      o.selected = String(v) === String(value);
      sel.appendChild(o);
    }
    sel.addEventListener("change", () => onChange(sel.value));
    return sel;
  }

  // `applyAgain`: picking the active item still calls onChange (for settings that also act on the window, like
  // the sidebar's auto-hide, where picking "Never" again must open a sidebar that was collapsed by hand).
  function mkSegmented(options, value, onChange, label, applyAgain) {
    const group = el("div", "segmented");
    group.setAttribute("role", "radiogroup");
    if (label) group.setAttribute("aria-label", label);
    for (const [v, l] of options) {
      const b = el("button", `segmented-item${v === value ? " active" : ""}`, l);
      b.type = "button";
      b.setAttribute("role", "radio");
      b.setAttribute("aria-checked", v === value ? "true" : "false");
      b.addEventListener("click", () => {
        if (v === value && !applyAgain) return;
        onChange(v);
      });
      group.appendChild(b);
    }
    return group;
  }

  function mkButton(label, kind, onClick, aria) {
    const b = el("button", `panel-btn ${kind}`, label);
    b.type = "button";
    if (aria) b.setAttribute("aria-label", aria);
    b.addEventListener("click", onClick);
    return b;
  }

  // Confirm and form dialogs over a page (Figma "Dialog / New profile", "Dialog / Delete profile"): a centred 360 px
  // card with title, note, optional body and right-aligned buttons. Escape or a click outside the card cancels.
  function closeDialog() {
    const open = overlay.querySelector(".dlg-scrim");
    if (open) open.remove();
  }

  function showDialog({ title, note, body, actions, onCancel }) {
    closeDialog();
    const scrim = el("div", "dlg-scrim");
    const card = el("div", "dlg-card");
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-label", title);
    card.append(el("h2", "dlg-title", title));
    if (note) card.appendChild(el("div", "dlg-note", note));
    if (body) card.appendChild(body);
    const row = el("div", "dlg-actions");
    row.append(...actions);
    card.appendChild(row);
    const cancel = () => {
      closeDialog();
      if (onCancel) onCancel();
    };
    scrim.addEventListener("mousedown", (ev) => {
      if (ev.target === scrim) cancel();
    });
    scrim.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        ev.stopPropagation();
        cancel();
      }
    });
    scrim.appendChild(card);
    overlay.appendChild(scrim);
    return { cancel, card };
  }

  function showProfileDeleteDialog(p) {
    if (overlay.querySelector(".dlg-scrim")) return;
    const dlg = showDialog({
      title: `Delete \u201c${p.name}\u201d profile?`,
      note: "Its history, cookies, saved tabs and bookmarks are removed from this Mac. This cannot be undone.",
      onCancel: () => {
        state.profileDelete = null;
      },
      actions: [
        mkButton("Cancel", "secondary", () => dlg.cancel()),
        mkButton("Delete profile", "danger", () => {
          state.profileDelete = null;
          closeDialog();
          sendFn("profile_delete", { id: p.id, confirmed: true });
          renderCurrentPanel();
        }),
      ],
    });
    dlg.card.querySelector(".panel-btn").focus();
  }

  function showProfileDialog() {
    if (overlay.querySelector(".dlg-scrim")) return;
    const name = el("input", "panel-input");
    name.placeholder = "Profile name";
    name.maxLength = 40;
    name.value = state.profileForm.name;
    name.setAttribute("aria-label", "Profile name");
    name.addEventListener("input", () => {
      state.profileForm.name = name.value;
      create.disabled = name.value.trim().length === 0;
    });
    const copyRow = el("div", "dlg-row");
    copyRow.append(
      el("span", "setting-row-title", "Import bookmarks from current profile"),
      mkSwitch(state.profileForm.copy, (v) => {
        state.profileForm.copy = v;
      }, false, "Import bookmarks from current profile"),
    );
    if (!state.profileForm.look) state.profileForm.look = { icon: "person", color: freeProfileColor() };
    const look = state.profileForm.look;
    const picker = profileAppearancePicker(look, () => state.profileForm?.name || "", () => {});
    name.addEventListener("input", () => picker.redraw());
    const body = el("div", "dlg-body");
    body.append(name, picker.wrap, copyRow);
    const submit = () => {
      const value = state.profileForm.name.trim();
      if (!value) return;
      sendFn("profile_create", { name: value, copy_bookmarks: state.profileForm.copy, icon: look.icon, color: look.color });
      state.profileForm = null;
      closeDialog();
      renderCurrentPanel();
    };
    const create = mkButton("Create", "primary", submit);
    create.disabled = name.value.trim().length === 0;
    name.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") submit();
    });
    const dlg = showDialog({
      title: "New profile",
      note: "Each profile keeps its own cookies, history, passwords and tabs.",
      body,
      onCancel: () => {
        state.profileForm = null;
      },
      actions: [mkButton("Cancel", "secondary", () => dlg.cancel()), create],
    });
    setTimeout(() => name.focus(), 0);
  }

  function renderProfilesSection(col) {
    const { list, supported } = state.profiles;
    if (!supported) {
      col.appendChild(el("div", "panel-warn-box", "Separate profiles need macOS 14 or later."));
    }
    const card = addSection(col, "Profiles");
    for (const p of list) {
      const hint = p.is_active ? (p.is_default ? "Current profile · Default" : "Current profile") : p.is_default ? "Default profile" : "Separate sign-ins and history";
      const actions = el("div", "setting-actions");
      if (!p.is_active) {
        actions.appendChild(mkButton("Switch", "ghost", () => sendFn("profile_switch", { id: p.id }), `Switch to ${p.name}`));
        if (!p.is_default) {
          actions.appendChild(mkButton("Delete", "danger", () => {
            state.profileDelete = p.id;
            renderCurrentPanel();
          }, `Delete ${p.name}`));
        }
      }
      const row = mkRow(p.name, hint, actions);
      const face = el("button", "profile-face", null);
      face.type = "button";
      face.title = "Change icon";
      face.setAttribute("aria-label", `Change the icon of ${p.name}`);
      face.appendChild(profileAvatar(p, true));
      face.addEventListener("click", () => showProfileAppearanceDialog(p));
      // The avatar sits with the name, so the row keeps its two sides: who, and what you can do.
      const lead = el("div", "setting-row-lead");
      lead.append(face, row.firstChild);
      row.prepend(lead);
      card.appendChild(row);
      if (state.profileDelete === p.id) showProfileDeleteDialog(p);
    }
    const addBtn = mkButton("New profile", "primary", () => {
      state.profileForm = { name: "", copy: false };
      renderCurrentPanel();
    });
    addBtn.disabled = !supported;
    card.appendChild(mkRow("Add a profile", "Starts empty. Nothing is shared between profiles.", addBtn));
    if (state.profileForm) showProfileDialog();
  }

  // Settings > Import (U-27): every browser this Mac has, as onboarding offers them, then the backup that used
  // to sit under Profiles.
  function renderImportSection(col) {
    const run = state.importState;
    const from = addSection(col, "From another browser");
    if (!state.importSources.length) from.appendChild(mkRow("Looking for browsers on this Mac…", null));
    for (const src of state.importSources) {
      const mine = run && run.source === src.id;
      let hint = src.detail || "";
      if (mine && run.status === "running") hint = "Importing…";
      else if (mine && run.status === "done") {
        const withHistory = run.history !== null && run.history !== undefined;
        hint = `${run.imported} imported${run.already ? ` · ${run.already} already here` : ""}${withHistory ? ` · ${run.history} history entries` : ""}`;
      } else if (mine) hint = `Not imported: ${run.error}`;
      // macOS keeps Lethe out of Safari's files: the row offers the exported file instead (U-26).
      const label = mine && run.status === "running" ? "Importing…" : src.blocked ? "Choose exported file…" : "Import";
      const btn = mkButton(label, "ghost", () => {
        if (src.blocked) {
          state.importState = { source: "file", status: "running", imported: 0, error: null };
          sendFn("bookmarks_import", { source: "file", history: false });
          renderCurrentPanel();
          return;
        }
        if (src.profiles?.length) {
          showImportDialog(src);
          return;
        }
        state.importState = { source: src.id, status: "running", imported: 0, error: null };
        sendFn("bookmarks_import", { source: src.id, history: state.importHistory });
        renderCurrentPanel();
      }, `Import from ${src.name}`);
      btn.disabled = Boolean(run && run.status === "running");
      const row = mkRow(src.name, hint, btn);
      if (mine && run.status === "failed") row.querySelector(".setting-row-hint")?.classList.add("danger");
      if (src.blocked) row.classList.add("is-dim");
      from.appendChild(row);
    }
    if (state.importSources.length) {
      from.appendChild(mkRow("Don’t see your browser?", "Export its bookmarks as an HTML file, then import it with Bookmarks file."));
    }
    const choice = historyChoice();
    choice.classList.add("settings-import-history");
    col.appendChild(choice);

    const pw = addSection(col, "Passwords");
    pw.appendChild(mkRow("From a CSV file", "Chrome, Safari, Firefox, Bitwarden and 1Password can export one. Lethe saves the passwords securely and does not keep the file.", mkButton(
      "Choose file…", "ghost", () => sendFn("passwords_import_choose", {}), "Import passwords from a CSV file",
    )));

    // Backup (FR-SET-12): bookmarks as HTML and settings; never passwords or cookies.
    const backup = addSection(col, "Backup");
    for (const [title, hint, label, cmd] of [
      ["Export data", "Bookmarks (HTML) and settings, saved to a folder you choose.", "Export…", "backup_export"],
      ["Import data", "From a bookmarks HTML file or a settings backup.", "Import…", "backup_import"],
    ]) {
      backup.appendChild(mkRow(title, hint, mkButton(label, "ghost", () => sendFn(cmd, {}), title)));
    }
  }

  function renderArchivedRows(list) {
    if (!list) return;
    list.replaceChildren();
    const { items, total } = state.archived;
    if (items.length === 0) {
      const sb = state.settingsState && state.settingsState.settings && state.settingsState.settings.sidebar;
      const days = (sb && sb.archive_after_days) || 7;
      list.appendChild(el(
        "div",
        "panel-empty",
        total === 0
          ? `No archived tabs. Tabs you have not used for ${days} days appear here.`
          : "No matching archived tabs",
      ));
      return;
    }
    const card = el("div", "page-card");
    for (const item of items) {
      const row = el("div", "panel-list-row page-row");
      const main = el("div", "panel-list-main page-row-main", null);
      main.append(
        svgIcon(GLOBE_ICON),
        el("span", "panel-row-title", item.title || item.url),
        el("span", "page-row-host", `${hostOf(item.url)}  ·  Archived ${formatDayGroup(item.archived_at)}`),
      );
      const restore = el("button", "panel-btn ghost sm", "Restore");
      restore.type = "button";
      restore.setAttribute("aria-label", `Restore ${item.title || item.url}`);
      restore.addEventListener("click", () => {
        sendFn("archived_tab_restore", { id: item.id });
        closeAllFn();
      });
      row.append(main, restore);
      card.appendChild(row);
    }
    list.appendChild(card);
  }

  function renderArchivedTabs() {
    const col = pageShell("Archived tabs");
    const { wrap, input } = pageSearch("Search archived tabs", state.archivedQuery, "Search archived tabs", (value) => {
      state.archivedQuery = value;
      sendFn("archived_tabs_query", { query: value });
    });
    col.appendChild(wrap);
    const list = el("div", "page-groups");
    list.id = "archived-rows";
    renderArchivedRows(list);
    col.appendChild(list);
    setTimeout(() => input.focus(), 0);
  }

  const FOLDER_ICON = ["M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"];
  const STAR_ICON = ["M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z"];

  function renderBookmarksNavAndRows(nav, list) {
    if (nav) {
      nav.replaceChildren();
      nav.appendChild(el("div", "bkm-nav-title", "Bookmarks"));
      const folders = state.bookmarksData.folders;
      const total = folders.reduce((sum, f) => sum + (f.count || 0), 0);
      // A folder lists what is inside it too, so its count includes its subfolders.
      const inside = (folder) =>
        folders.filter((f) => f.parent_id === folder.id).reduce((sum, f) => sum + inside(f), folder.count || 0);
      const items = [[null, "All bookmarks", total, STAR_ICON, 0]].concat(
        folderOrder(folders).map(({ folder, depth }) => [folder.id, folder.name, inside(folder), FOLDER_ICON, depth]),
      );
      for (const [id, name, count, icon, depth] of items) {
        const b = el("button", `panel-nav-item${selectedFolderId === id ? " active" : ""}`, null);
        b.type = "button";
        b.title = name;
        b.style.paddingInlineStart = `${10 + depth * 12}px`;
        b.append(svgIcon(icon), el("span", "bkm-nav-name", name), el("span", "bkm-nav-count", String(count ?? "")));
        b.addEventListener("click", () => {
          selectedFolderId = id;
          sendFn("bookmarks_query", { folder_id: id, query: state.bookmarksQuery });
        });
        nav.appendChild(b);
      }
    }
    const heading = document.getElementById("bkm-heading");
    if (heading) {
      const folder = state.bookmarksData.folders.find((f) => f.id === selectedFolderId);
      heading.textContent = folder ? folder.name : "All bookmarks";
    }
    const tidy = document.getElementById("bkm-remove-empty");
    if (tidy) tidy.hidden = emptyFolders(state.bookmarksData.folders).length === 0;
    if (!list) return;
    list.replaceChildren();
    const bkms = state.bookmarksData.bookmarks;
    if (bkms.length === 0) {
      list.appendChild(el("div", "panel-empty", "No bookmarks in this folder"));
      return;
    }
    const card = el("div", "page-card");
    for (const b of bkms) {
      const row = el("div", "panel-list-row page-row");
      const main = el("button", "panel-list-main page-row-main bkm-row-main", null);
      main.type = "button";
      const text = el("span", "bkm-row-text", null);
      text.append(el("span", "panel-row-title", b.title), el("span", "panel-row-sub", hostOf(b.url)));
      main.append(svgIcon(GLOBE_ICON), text);
      main.addEventListener("click", () => {
        sendFn("navigate", { input: b.url });
        closeAllFn();
      });
      const folder = state.bookmarksData.folders.find((f) => f.id === b.folder_id);
      const editBtn = el("button", "icon-btn sm page-row-action", null);
      editBtn.type = "button";
      editBtn.setAttribute("aria-label", `Edit ${b.title}`);
      editBtn.appendChild(svgIcon(["M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"]));
      editBtn.addEventListener("click", () => {
        state.bookmarkStatus = {
          url: b.url,
          bookmarked: true,
          bookmark: b,
          folders: state.bookmarksData.folders || [],
        };
        openPanel("add_bookmark");
      });
      const del = el("button", "icon-btn sm page-row-action", null);
      del.type = "button";
      del.setAttribute("aria-label", `Delete ${b.title}`);
      del.appendChild(svgIcon(["M3 6h18", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6", "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"]));
      del.addEventListener("click", () => sendFn("bookmark_remove", { id: b.id, url: b.url }));
      row.append(main);
      if (folder) {
        const chip = el("span", "bkm-folder-chip", null);
        chip.append(svgIcon(FOLDER_ICON, 12), el("span", null, folder.name));
        row.append(chip);
      }
      row.append(editBtn, del);
      card.appendChild(row);
    }
    list.appendChild(card);
  }

  /** A browser with several profiles: everything into this one, or one profile each (FR-BKM-05). */
  function showImportDialog(source) {
    let separate = false;
    // A profile without bookmarks is only worth bringing for its history.
    const picked = new Map(source.profiles.map((p) => [p.folder, p.bookmarks > 0]));
    const body = el("div", "dlg-body");
    const radios = el("div", "dlg-choices");
    radios.setAttribute("role", "radiogroup");
    radios.setAttribute("aria-label", "Import into");
    radios.appendChild(el("span", "setting-row-title", "Import into"));
    const choice = (value, text) => {
      const row = el("label", "dlg-choice");
      const input = el("input");
      input.type = "radio";
      input.name = "import-into";
      input.checked = value === separate;
      input.addEventListener("change", () => {
        separate = value;
        sync();
      });
      row.append(input, el("span", null, text));
      radios.appendChild(row);
    };
    choice(false, `This profile (${state.importCurrent})`);
    choice(true, `Separate profiles, one per ${source.name} profile`);
    const list = el("div", "dlg-choices dlg-profiles");
    const history = historyChoice();
    history.querySelector("input").addEventListener("change", () => sync());
    body.append(radios, list, history);

    const chosen = () =>
      source.profiles.filter((p) => picked.get(p.folder) && (p.bookmarks > 0 || state.importHistory));
    const run = mkButton("Import", "primary", () => {
      closeDialog();
      if (currentPanel === "settings") {
        // Settings > Import shows the result on the browser's row.
        state.importState = { source: source.id, status: "running", imported: 0, error: null };
        renderCurrentPanel();
      }
      if (separate) {
        const folders = chosen().map((p) => p.folder);
        sendFn("import_profiles", { source: source.id, folders, history: state.importHistory });
      } else {
        sendFn("bookmarks_import", { source: source.id, history: state.importHistory, restore: false });
      }
    });

    function sync() {
      list.hidden = !separate;
      list.replaceChildren();
      const newNames = () => new Set(chosen().filter((p) => !p.exists).map((p) => p.name.toLowerCase()));
      for (const p of source.profiles) {
        const checked = picked.get(p.folder) && (p.bookmarks > 0 || state.importHistory);
        const full =
          !p.exists && !checked && !newNames().has(p.name.toLowerCase()) && newNames().size >= state.importRoom;
        const what = p.bookmarks === 0 ? "history only" : `${p.bookmarks} ${p.bookmarks === 1 ? "bookmark" : "bookmarks"}`;
        const where = full ? "Profile limit reached (16)" : p.exists ? "existing profile" : "new profile";
        const row = el("label", "dlg-choice");
        const box = el("input");
        box.type = "checkbox";
        box.checked = Boolean(checked);
        box.disabled = full || (p.bookmarks === 0 && !state.importHistory);
        box.addEventListener("change", () => {
          picked.set(p.folder, box.checked);
          sync();
        });
        row.append(box, el("span", null, `${p.name}: ${what} \u2192 ${where}`));
        list.appendChild(row);
      }
      run.disabled = separate && (chosen().length === 0 || newNames().size > state.importRoom);
    }

    const dlg = showDialog({
      title: `Import from ${source.name}`,
      note: "Passwords and cookies are not imported.",
      body,
      // The history box on the page behind shows what was ticked here.
      onCancel: () => renderCurrentPanel(),
      actions: [mkButton("Cancel", "secondary", () => dlg.cancel()), run],
    });
    sync();
    dlg.card.querySelector("input").focus();
  }

  /** Folders with no bookmark at any depth, apart from the default one. */
  function emptyFolders(folders) {
    const used = (f) => f.count > 0 || folders.some((child) => child.parent_id === f.id && used(child));
    return folders.filter((f) => !used(f) && !(f.parent_id === null && f.name === "Bookmarks"));
  }

  function showRemoveEmptyDialog(count) {
    const dlg = showDialog({
      title: "Remove empty folders?",
      note: `Remove ${count} empty ${count === 1 ? "folder" : "folders"} from ${state.importCurrent}? Bookmarks are not affected.`,
      actions: [
        mkButton("Cancel", "secondary", () => dlg.cancel()),
        mkButton("Remove", "danger", () => {
          closeDialog();
          sendFn("bookmark_folders_remove_empty", {});
        }),
      ],
    });
    dlg.card.querySelector(".panel-btn").focus();
  }

  /** Off by default: history is more private than bookmarks (FR-BKM-03). */
  function historyChoice() {
    const label = el("label", "import-history");
    const box = el("input");
    box.type = "checkbox";
    box.checked = state.importHistory;
    box.addEventListener("change", () => {
      state.importHistory = box.checked;
    });
    label.append(box, el("span", null, "Also import history (last 90 days)"));
    return label;
  }

  function renderBookmarks() {
    const layout = el("div", "bkm-layout");
    const nav = el("nav", "bkm-nav");
    nav.id = "bkm-folders-nav";

    // One menu for every place to import from; the app says which ones this Mac has.
    const RESTORE = "restore:";
    const impMenu = mkSelect(
      [["", "Import from…"], ...state.importSources.map((s) => [s.id, s.name])],
      "",
      (choice) => {
        impMenu.value = "";
        if (!choice) return;
        const restore = choice.startsWith(RESTORE);
        const source = restore ? choice.slice(RESTORE.length) : choice;
        const several = state.importSources.find((s) => s.id === source && s.profiles?.length);
        if (several && !restore) showImportDialog(several);
        else sendFn("bookmarks_import", { source, history: !restore && state.importHistory, restore });
      },
      "Import bookmarks from",
    );
    // Bookmarks that are here already go back into the folders the source has them in.
    const again = el("optgroup");
    again.label = "Restore folder structure from";
    for (const s of state.importSources) {
      const option = el("option", null, s.name);
      option.value = RESTORE + s.id;
      again.appendChild(option);
    }
    impMenu.appendChild(again);
    const scroll = el("div", "page-scroll");
    const col = el("div", "page-column");
    const head = el("div", "page-header");
    const heading = el("h2", "settings-title", "All bookmarks");
    heading.id = "bkm-heading";
    head.append(heading, impMenu);
    col.append(head, historyChoice());
    const { wrap } = pageSearch("Search bookmarks", state.bookmarksQuery, "Search bookmarks", (value) => {
      state.bookmarksQuery = value;
      sendFn("bookmarks_query", { folder_id: selectedFolderId, query: value });
    });
    col.appendChild(wrap);
    const list = el("div", "page-groups");
    list.id = "bookmarks-rows";
    const tidy = mkButton("Remove empty folders\u2026", "secondary", () =>
      showRemoveEmptyDialog(emptyFolders(state.bookmarksData.folders).length),
    );
    tidy.id = "bkm-remove-empty";
    tidy.hidden = emptyFolders(state.bookmarksData.folders).length === 0;
    col.appendChild(tidy);
    renderBookmarksNavAndRows(nav, list);
    col.appendChild(list);
    scroll.appendChild(col);

    const closeBtn = el("button", "icon-btn settings-close", null);
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", "Close panel");
    closeBtn.appendChild(svgIcon(["M18 6 6 18M6 6l12 12"]));
    closeBtn.addEventListener("click", closeAllFn);
    layout.append(nav, scroll);
    modal.append(layout, closeBtn);
  }

  // Dialogs (Figma "Dialog / *"): a title, a short note, options and actions, with no close button.
  function dialogHeader(titleText) {
    modal.classList.add("panel-dialog");
    modal.appendChild(el("h2", "dialog-title", titleText));
  }

  // The browsing data page, lethe://data (U-15): what is kept, clearing it, and per-site data.
  function renderClearData() {
    const col = pageShell("Browsing data");
    const data = state.data;
    const form = state.dataForm;
    const group = (label) => {
      const wrap = el("section", "page-group");
      wrap.appendChild(el("div", "page-group-label", label));
      const card = el("div", "page-card");
      wrap.appendChild(card);
      col.appendChild(wrap);
      return card;
    };
    const line = (title, note, right) => {
      const row = el("div", "data-row");
      const text = el("div", "data-text");
      text.appendChild(el("span", "data-title", title));
      if (note) text.appendChild(el("span", "data-note", note));
      row.appendChild(text);
      if (right) row.appendChild(right);
      return row;
    };
    // A question in place, answered before anything is removed.
    const confirmStrip = (question, action, run) => {
      const strip = el("div", "data-confirm");
      strip.setAttribute("role", "alertdialog");
      strip.setAttribute("aria-label", question);
      const yes = mkButton(action, "primary", () => {
        state.dataConfirm = null;
        run();
        renderCurrentPanel();
      });
      const no = mkButton("Cancel", "ghost", () => {
        state.dataConfirm = null;
        renderCurrentPanel();
      });
      strip.append(el("span", "data-title", question), no, yes);
      setTimeout(() => no.focus(), 0);
      return strip;
    };

    const storage = group("Storage");
    const size = (n) => el("span", "data-value", data ? formatBytes(n) : "…");
    const kept = data ? data.sites.length : 0;
    storage.append(
      line("Cache", "Images and files kept to load pages faster.", size(data?.cache_bytes)),
      line(
        "Cookies and site data",
        data ? `${kept} ${kept === 1 ? "site keeps" : "sites keep"} data on this Mac.` : "Reading…",
        size(data?.site_bytes),
      ),
    );

    const clearing = group("Clear browsing data");
    // PRD 13.2: range defaults to 7 days; history, cookies and cache on; saved passwords off.
    const seg = el("div", "panel-segmented");
    seg.setAttribute("role", "radiogroup");
    seg.setAttribute("aria-label", "Time range");
    for (const [val, label] of [["hour", "Last hour"], ["day", "24 hours"], ["week", "7 days"], ["all", "All time"]]) {
      const btn = el("button", `panel-seg-btn${val === form.range ? " active" : ""}`, label);
      btn.type = "button";
      btn.setAttribute("role", "radio");
      btn.setAttribute("aria-checked", val === form.range ? "true" : "false");
      btn.addEventListener("click", () => {
        form.range = val;
        for (const other of seg.children) {
          other.classList.toggle("active", other === btn);
          other.setAttribute("aria-checked", other === btn ? "true" : "false");
        }
        withdraw();
      });
      seg.appendChild(btn);
    }
    clearing.appendChild(line("Time range", "", seg));
    const hint = el("div", "data-note data-hint", "All saved passwords are removed, whatever the time range.");
    const foot = el("div", null);
    // The button, or the question that follows it.
    const showFoot = () => {
      foot.replaceChildren();
      if (state.dataConfirm === "clear") {
        foot.appendChild(confirmStrip("Clear the selected data? This can’t be undone.", "Clear", () => {
          sendFn("clear_data", {
            range: form.range,
            history: form.history,
            cache: form.cache,
            cookies: form.cookies,
            passwords: form.passwords,
          });
        }));
        return;
      }
      const actions = el("div", "data-actions");
      const clear = mkButton("Clear data", "primary", () => {
        state.dataConfirm = "clear";
        showFoot();
      });
      clear.disabled = !(form.history || form.cookies || form.cache || form.passwords);
      actions.appendChild(clear);
      foot.appendChild(actions);
    };
    // A changed choice takes back a question that was about the old one.
    const withdraw = () => {
      if (state.dataConfirm === "clear") state.dataConfirm = null;
      hint.hidden = !form.passwords;
      showFoot();
    };
    for (const [key, label] of [
      ["history", "Browsing history"],
      ["cookies", "Cookies and site data"],
      ["cache", "Cached images and files"],
      ["passwords", "Saved passwords"],
    ]) {
      const row = el("label", "data-check");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.checked = form[key];
      box.addEventListener("change", () => {
        form[key] = box.checked;
        withdraw();
      });
      row.append(box, el("span", null, label));
      clearing.appendChild(row);
    }
    hint.hidden = !form.passwords;
    clearing.append(hint, foot);
    showFoot();

    const sites = group("Sites");
    const { wrap, input } = pageSearch("Search sites", state.dataSiteQuery, "Search sites", (value) => {
      state.dataSiteQuery = value;
      renderSiteRows(document.getElementById("data-sites"));
    });
    input.id = "data-site-search";
    const list = el("div", "data-sites");
    list.id = "data-sites";
    renderSiteRows(list);
    sites.append(wrap, list);
    if (data && data.sites.length > 0) {
      if (state.dataConfirm === "sites") {
        sites.appendChild(confirmStrip("Remove the data of every site? You will be signed out.", "Remove all", () => {
          sendFn("site_data_remove", { site: null });
        }));
      } else {
        const actions = el("div", "data-actions");
        actions.appendChild(mkButton("Remove all site data", "ghost", () => {
          state.dataConfirm = "sites";
          renderCurrentPanel();
        }));
        sites.appendChild(actions);
      }
    }
  }

  function renderSiteRows(list) {
    if (!list) return;
    list.replaceChildren();
    if (!state.data) {
      list.appendChild(el("div", "panel-empty", "Reading…"));
      return;
    }
    const query = state.dataSiteQuery.trim().toLowerCase();
    const found = state.data.sites.filter((s) => s.site.toLowerCase().includes(query));
    if (found.length === 0) {
      list.appendChild(el("div", "panel-empty", query ? "No matching site" : "No site keeps data"));
      return;
    }
    for (const item of found) {
      const row = el("div", "data-row");
      const text = el("div", "data-text");
      const kinds = item.types.join(", ");
      text.append(
        el("span", "data-title", item.site),
        el("span", "data-note", kinds.charAt(0).toUpperCase() + kinds.slice(1)),
      );
      row.append(text, mkButton("Remove", "ghost", () => sendFn("site_data_remove", { site: item.site }), `Remove data of ${item.site}`));
      list.appendChild(row);
    }
  }

  // Confirm before closing several tabs (FR-TAB-17); Figma "Dialog / Close multiple tabs".
  function renderCloseTabs() {
    const info = state.closeTabs;
    if (!info) {
      closeAllFn();
      return;
    }
    dialogHeader(`Close ${info.count} tabs?`);
    const body = el("div", "panel-form");
    body.appendChild(el("div", "panel-note", "Pinned tabs stay open. You can reopen closed tabs with \u21e7\u2318T."));
    const row = el("label", "panel-switch-row");
    const dont = document.createElement("input");
    dont.type = "checkbox";
    dont.className = "panel-switch";
    dont.setAttribute("role", "switch");
    row.append(el("span", null, "Don\u2019t ask again"), dont);
    const actions = el("div", "panel-actions");
    const cancel = el("button", "panel-btn ghost", "Cancel");
    cancel.type = "button";
    cancel.addEventListener("click", () => {
      state.closeTabs = null;
      closeAllFn();
    });
    const ok = el("button", "panel-btn primary", "Close tabs");
    ok.type = "button";
    ok.addEventListener("click", () => {
      if (dont.checked) sendFn("settings_update", { patch: { sidebar: { confirm_close_many_tabs: false } } });
      if (info.action === "below") sendFn("tab_close_below", { tab: info.tab, confirmed: true });
      else sendFn("tab_close_others", { keep: info.tab, confirmed: true });
      state.closeTabs = null;
      closeAllFn();
    });
    actions.append(cancel, ok);
    body.append(row, actions);
    modal.appendChild(body);
    setTimeout(() => cancel.focus(), 0);
  }

  // Downloads popover (Figma 17:5246): header with Clear, one 36 px file tile per item with name, status line,
  // a thin progress bar while active and a trailing action; no close button, the scrim closes it.
  const DL_ICONS = {
    download: ["M12 15V3", "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4", "m7 10 5 5 5-5"],
    file: ["M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z", "M14 2v4a2 2 0 0 0 2 2h4", "M10 9H8", "M16 13H8", "M16 17H8"],
    image: ["M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z", "M9 10a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z", "m21 15-3.09-3.09a2 2 0 0 0-2.82 0L6 21"],
    alert: ["m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3", "M12 9v4", "M12 17h.01"],
    trash: ["M3 6h18", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6", "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2", "M10 11v6", "M14 11v6"],
    pause: ["M9 5v14", "M15 5v14"],
    play: ["m7 4 12 8-12 8Z"],
    retry: ["M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8", "M21 3v5h-5", "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16", "M8 16H3v5"],
  };

  function downloadIconFor(dl) {
    if (dl.state === "failed" || dl.state === "cancelled") return DL_ICONS.alert;
    if (dl.state === "active" || dl.state === "paused") return DL_ICONS.download;
    return /\.(png|jpe?g|gif|webp|svg|heic|avif)$/i.test(dl.filename || "") ? DL_ICONS.image : DL_ICONS.file;
  }

  function dlIconButton(label, paths, onClick) {
    const b = el("button", "icon-btn dl-action", null);
    b.type = "button";
    b.title = label;
    b.setAttribute("aria-label", label);
    b.appendChild(svgIcon(paths, 14));
    b.addEventListener("click", (ev) => {
      ev.stopPropagation();
      onClick();
    });
    return b;
  }

  function downloadMeta(dl) {
    const sizes = dl.total_bytes
      ? `${formatBytes(dl.received_bytes)} of ${formatBytes(dl.total_bytes)}`
      : `${formatBytes(dl.received_bytes || 0)} downloaded`;
    let text;
    if (dl.state === "active") text = sizes;
    else if (dl.state === "paused") text = dl.error === "restart" ? "Paused, will restart" : `Paused · ${sizes}`;
    else if (dl.state === "completed") text = dl.total_bytes ? `${formatBytes(dl.total_bytes)} · Completed` : "Completed";
    else if (dl.state === "cancelled") text = "Cancelled";
    else text = dl.error ? `Failed — ${dl.error}` : "Failed";
    return dl.private ? `Private · ${text}` : text;
  }

  // Without a known size the bar moves instead of claiming a share.
  function setDownloadBar(bar, dl) {
    const known = dl.total_bytes > 0;
    bar.classList.toggle("unknown", !known && dl.state === "active");
    bar.style.width = known ? `${Math.min(100, Math.round((dl.received_bytes / dl.total_bytes) * 100))}%` : "";
  }

  // Progress changes four times a second: update the rows in place so buttons keep their focus.
  // U-23: the sidebar's Downloads icon wears a ring while files arrive; it fills with the bytes received and
  // goes when no progress has come for two seconds (the download finished, paused or failed).
  let dlRingTimer = 0;
  function updateDownloadRing(items) {
    const btn = document.getElementById("btn-downloads");
    if (!btn) return;
    const known = items.filter((i) => i.total_bytes && i.total_bytes > 0);
    const total = known.reduce((sum, i) => sum + i.total_bytes, 0);
    const got = known.reduce((sum, i) => sum + Math.min(i.received_bytes, i.total_bytes), 0);
    const busy = items.length > 0;
    btn.classList.toggle("dl-active", busy);
    btn.classList.toggle("dl-unknown", busy && known.length === 0);
    btn.style.setProperty("--dl-progress", String(total ? got / total : 0));
    btn.setAttribute("aria-label", busy ? `Downloads, ${total ? Math.round((got / total) * 100) : 0}% received` : "Downloads");
    clearTimeout(dlRingTimer);
    if (busy) dlRingTimer = setTimeout(() => updateDownloadRing([]), 2000);
  }

  function updateDownloadProgress(items) {
    updateDownloadRing(items);
    for (const item of items) {
      const dl = state.downloads.find((d) => d.id === item.id);
      if (!dl) continue;
      dl.received_bytes = item.received_bytes;
      dl.total_bytes = item.total_bytes;
      if (currentPanel !== "downloads") continue;
      const row = modal.querySelector(`.dl-item[data-id="${item.id}"]`);
      if (!row) continue;
      row.querySelector(".dl-meta").textContent = downloadMeta(dl);
      const bar = row.querySelector(".dl-progress-bar");
      if (bar) setDownloadBar(bar, dl);
    }
  }

  function renderDownloads() {
    const head = el("div", "dl-head");
    head.appendChild(el("h2", "dl-title", "Downloads"));
    const clr = el("button", "dl-clear", null);
    clr.type = "button";
    clr.hidden = state.downloads.length === 0;
    clr.append(svgIcon(DL_ICONS.trash, 13), el("span", null, "Clear"));
    clr.addEventListener("click", () => sendFn("downloads_clear", {}));
    head.appendChild(clr);
    modal.appendChild(head);

    const list = el("div", "panel-scroll dl-list");
    if (state.downloads.length === 0) {
      list.appendChild(el("div", "panel-empty", "No downloads"));
    }
    const unfinished = (d) => d.state === "active" || d.state === "paused";
    const ordered = [...state.downloads.filter(unfinished), ...state.downloads.filter((d) => !unfinished(d))];
    let sawFinished = false;
    for (const dl of ordered) {
      if (!unfinished(dl) && !sawFinished) {
        sawFinished = true;
        if (state.downloads.some(unfinished)) list.appendChild(el("div", "dl-label", "Earlier"));
      }
      const row = el("div", `panel-dl-row dl-item${dl.state === "completed" ? " clickable" : ""}`);
      const tile = el("div", `dl-tile${dl.state === "failed" || dl.state === "cancelled" ? " failed" : ""}`);
      tile.appendChild(svgIcon(downloadIconFor(dl), 18));
      const info = el("div", "dl-info");
      info.appendChild(el("div", "dl-name", dl.filename));
      info.appendChild(el("div", `dl-meta${dl.state === "failed" || dl.state === "cancelled" ? " bad" : ""}`, downloadMeta(dl)));
      row.dataset.id = dl.id;
      if (unfinished(dl)) {
        const track = el("div", "dl-progress-track");
        const bar = el("div", "dl-progress-bar");
        setDownloadBar(bar, dl);
        track.appendChild(bar);
        info.appendChild(track);
      }
      const actions = el("div", "dl-actions");
      if (dl.state === "completed") {
        actions.appendChild(dlIconButton("Show in Finder", FOLDER_ICON, () => sendFn("download_show_in_finder", { id: dl.id })));
        row.addEventListener("click", () => sendFn("download_open", { id: dl.id, confirmed_executable: false }));
      } else if (dl.state === "failed" || dl.state === "cancelled") {
        const retry = el("button", "panel-btn ghost sm dl-retry", null);
        retry.type = "button";
        retry.append(svgIcon(DL_ICONS.retry, 13), el("span", null, "Retry"));
        retry.addEventListener("click", () => sendFn("download_retry", { id: dl.id }));
        actions.appendChild(retry);
      } else {
        const paused = dl.state === "paused";
        actions.appendChild(
          paused
            ? dlIconButton("Resume download", DL_ICONS.play, () => sendFn("download_resume", { id: dl.id }))
            : dlIconButton("Pause download", DL_ICONS.pause, () => sendFn("download_pause", { id: dl.id })),
        );
        actions.appendChild(dlIconButton("Cancel download", ["M18 6 6 18M6 6l12 12"], () => sendFn("download_cancel", { id: dl.id })));
      }
      row.append(tile, info, actions);
      list.appendChild(row);
    }
    if (state.execPrompt) {
      const box = el("div", "panel-warn-box");
      box.appendChild(el("div", "panel-row-title", `Open executable "${state.execPrompt.filename}"?`));
      box.appendChild(el("div", "panel-row-sub", "Executables can modify your Mac. Only open files from trusted sources."));
      const row = el("div", "panel-actions");
      const no = el("button", "panel-btn ghost sm", "Cancel");
      no.type = "button";
      no.addEventListener("click", () => {
        state.execPrompt = null;
        renderCurrentPanel();
      });
      const yes = el("button", "panel-btn danger sm", "Open anyway");
      yes.type = "button";
      yes.addEventListener("click", () => {
        const id = state.execPrompt.id;
        state.execPrompt = null;
        sendFn("download_open", { id, confirmed_executable: true });
        renderCurrentPanel();
      });
      row.append(no, yes);
      box.appendChild(row);
      list.prepend(box);
    }
    modal.appendChild(list);
  }

  function certificateBlock(cert) {
    const day = (ms) => new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
    const more = cert.names > 1 ? ` (+${cert.names - 1} more)` : "";
    const block = el("div", "cert-block");
    for (const [label, value] of [
      ["Issued to", cert.subject + more],
      ["Issued by", cert.issuer],
      ["Valid from", day(cert.valid_from_ms)],
      ["Valid until", day(cert.valid_until_ms)],
    ]) {
      const row = el("div", "cert-row");
      row.append(el("span", "panel-row-sub", label), el("span", "cert-value", value));
      block.appendChild(row);
    }
    const shown = state.shownFingerprint === cert.fingerprint;
    const toggle = el("button", "panel-btn ghost sm", shown ? "Hide fingerprint" : "Show fingerprint");
    toggle.type = "button";
    toggle.setAttribute("aria-expanded", shown ? "true" : "false");
    toggle.addEventListener("click", () => {
      state.shownFingerprint = shown ? null : cert.fingerprint;
      renderCurrentPanel();
    });
    const actions = el("div", "panel-inline-group");
    actions.appendChild(toggle);
    block.appendChild(actions);
    if (shown) {
      const copy = el("button", "panel-btn ghost sm", "Copy");
      copy.type = "button";
      copy.setAttribute("aria-label", "Copy fingerprint");
      copy.addEventListener("click", () => sendFn("copy_text", { text: cert.fingerprint }));
      actions.appendChild(copy);
      block.appendChild(el("div", "cert-fingerprint", `SHA-256 ${cert.fingerprint}`));
    }
    return block;
  }

  function renderSiteInfo() {
    modal.appendChild(headerRow("Site info"));
    const info = state.siteInfo;
    if (!info) {
      modal.appendChild(el("div", "panel-empty", "Loading site details..."));
      return;
    }
    const body = el("div", "panel-form");
    const statusText = info.security === "secure" ? "Connection is secure" : "Connection is not secure";
    const statusRow = el("div", `site-status ${info.security}`);
    statusRow.append(el("span", "panel-row-title", statusText), el("span", "panel-row-sub", info.cert_summary));
    body.appendChild(statusRow);
    if (info.certificate) body.appendChild(certificateBlock(info.certificate));
    body.appendChild(el("div", "panel-row-sub", `Origin: ${info.origin || "local"} · Cookies: ${info.cookie_count}`));

    const zoomRow = el("div", "panel-list-row");
    zoomRow.appendChild(el("span", "panel-row-title", `Zoom (${info.zoom_pct}%)`));
    const zGrp = el("div", "panel-inline-group");
    const zOut = el("button", "panel-btn ghost sm", "−");
    zOut.type = "button";
    zOut.addEventListener("click", () => sendFn("site_zoom_step", { delta_pct: -10 }));
    const zDefault = info.default_zoom_pct || 100;
    const zReset = el("button", "panel-btn ghost sm", `${zDefault}%`);
    zReset.type = "button";
    zReset.title = "Back to the default zoom";
    zReset.disabled = info.zoom_pct === zDefault;
    zReset.addEventListener("click", () => sendFn("site_zoom_reset", {}));
    const zIn = el("button", "panel-btn ghost sm", "+");
    zIn.type = "button";
    zIn.addEventListener("click", () => sendFn("site_zoom_step", { delta_pct: 10 }));
    zGrp.append(zOut, zReset, zIn);
    zoomRow.appendChild(zGrp);
    body.appendChild(zoomRow);

    if (info.host) {
      const blkRow = el("div", "panel-list-row");
      blkRow.appendChild(el("span", "panel-row-title", "Tracker & ad blocking"));
      const blkBtn = el("button", "panel-btn ghost sm", info.blocker_exempt ? "Off for site" : "On for site");
      blkBtn.type = "button";
      blkBtn.addEventListener("click", () => {
        sendFn("site_blocker_toggle", { host: info.host, enabled: info.blocker_exempt });
      });
      blkRow.appendChild(blkBtn);
      body.appendChild(blkRow);
    }

    body.appendChild(el("div", "panel-group-label", "Permissions"));
    for (const p of info.permissions) {
      const prow = el("div", "panel-list-row");
      const name = p.permission[0].toUpperCase() + p.permission.slice(1);
      prow.appendChild(el("span", "panel-row-title", p.site ? `${name} · ${siteName(p.site)}` : name));
      const sel = el("select", "panel-input compact");
      for (const optVal of ["ask", "allow", "block"]) {
        const opt = el("option", null, optVal[0].toUpperCase() + optVal.slice(1));
        opt.value = optVal;
        opt.selected = p.decision === optVal;
        sel.appendChild(opt);
      }
      sel.addEventListener("change", () => {
        sendFn("site_permission_set", { origin: p.origin, permission: p.permission, decision: sel.value });
      });
      prow.appendChild(sel);
      body.appendChild(prow);
    }
    if (info.origin && /^https?:/.test(info.origin)) {
      const more = mkButton("Site settings…", "ghost sm", () => {
        state.siteDetail = info.origin;
        sendFn("open_panel", { panel: "settings", section: "sites" });
      }, `Settings for ${siteName(info.origin)}`);
      more.classList.add("site-settings-link");
      body.appendChild(more);
    }
    modal.appendChild(body);
  }

  // Settings > Sites (U-27): defaults for sites never answered, then every site with its own answers, zoom or
  // blocker exception, each with a detail view.
  const SITE_KINDS = [["camera", "Camera"], ["microphone", "Microphone"], ["location", "Location"]];

  function siteSummary(site, defaultZoom) {
    const parts = site.permissions.map((p) => {
      const kind = (SITE_KINDS.find(([k]) => k === p.permission) || [p.permission, p.permission])[1];
      return `${kind} ${p.decision === "allow" ? "allowed" : "blocked"}`;
    });
    if (site.zoom_pct !== (defaultZoom || 100)) parts.push(`Zoom ${site.zoom_pct}%`);
    if (site.blocker_off) parts.push("Blocker off");
    return parts.join(" · ") || "No changes";
  }

  function renderSitesSection(col, s, patch) {
    const sites = state.sites || [];
    const defaultZoom = (s.sites && s.sites.default_zoom) || 100;
    const detail = state.siteDetail && (sites.find((x) => x.origin === state.siteDetail)
      || { origin: state.siteDetail, host: siteName(state.siteDetail), permissions: [], zoom_pct: defaultZoom, blocker_off: false });
    if (detail) {
      const head = el("div", "site-detail-head");
      const back = mkButton("‹ All sites", "ghost sm", () => {
        state.siteDetail = null;
        renderCurrentPanel();
      }, "Back to all sites");
      head.append(back, el("div", "site-detail-name", detail.host));
      col.appendChild(head);
      const perms = addSection(col, "Permissions");
      for (const [kind, label] of SITE_KINDS) {
        const cur = (detail.permissions.find((p) => p.permission === kind) || {}).decision || "ask";
        perms.appendChild(mkRow(label, null, mkSelect(
          [["ask", "Ask"], ["allow", "Allow"], ["block", "Block"]],
          cur,
          (v) => {
            sendFn("site_permission_set", { origin: detail.origin, permission: kind, decision: v });
            sendFn("sites_query", {});
          },
          `${label} for ${detail.host}`,
        )));
      }
      const show = addSection(col, "Content");
      const zoomReset = mkButton(`Reset to ${defaultZoom}%`, "ghost", () => sendFn("site_zoom_clear", { origin: detail.origin }), `Reset zoom for ${detail.host}`);
      zoomReset.disabled = detail.zoom_pct === defaultZoom;
      show.appendChild(mkRow("Zoom", `${detail.zoom_pct}%`, zoomReset));
      const blocking = s.privacy.content_blocking;
      const blk = mkSwitch(!detail.blocker_off, (v) => sendFn("site_blocker_set", { host: detail.host, enabled: v }), !blocking, `Block trackers and ads on ${detail.host}`);
      show.appendChild(mkRow("Block trackers and ads", blocking ? "Turn off only for a site that breaks with it." : "Turned off for every site in Privacy & Security.", blk));
      const reset = addSection(col, null);
      reset.appendChild(mkRow("Forget this site", "Its answers and zoom go back to the defaults, and the blocker turns on again.", mkButton("Forget", "ghost", () => {
        sendFn("site_reset", { origin: detail.origin });
        state.siteDetail = null;
      }, `Forget ${detail.host}`)));
      return;
    }
    const defaults = addSection(col, "Default for sites you have not answered");
    for (const [kind, label] of SITE_KINDS) {
      const key = `block_${kind}`;
      defaults.appendChild(mkRow(label, `What a site gets when it first asks for your ${kind}.`, mkSegmented(
        [["ask", "Ask"], ["block", "Block"]],
        s.sites && s.sites[key] ? "block" : "ask",
        (v) => patch({ sites: { [key]: v === "block" } }),
        `${label} default`,
      )));
    }
    const zoomSec = addSection(col, "Zoom");
    zoomSec.appendChild(mkRow("Default zoom", "For every site that has no zoom of its own.", mkSelect(
      [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300].map((p) => [String(p), `${p}%`]),
      String(defaultZoom),
      (v) => patch({ sites: { default_zoom: Number(v) } }),
      "Default zoom",
    )));
    const list = addSection(col, "Sites with their own settings");
    if (!sites.length) {
      list.appendChild(mkRow("No sites yet", "A site shows here once you answer its camera, microphone or location request, change its zoom, or turn the blocker off for it."));
      return;
    }
    for (const site of sites) {
      list.appendChild(mkRow(site.host, siteSummary(site, defaultZoom), mkButton("Details", "ghost", () => {
        state.siteDetail = site.origin;
        renderCurrentPanel();
      }, `Details for ${site.host}`)));
    }
  }

  function renderPageActions() {
    modal.appendChild(headerRow("Page actions"));
    const body = el("div", "panel-menu-list");
    const zoom = state.siteInfo ? state.siteInfo.zoom_pct : 100;
    const zRow = el("div", "panel-list-row");
    zRow.appendChild(el("span", "panel-row-title", "Zoom"));
    const zGrp = el("div", "panel-inline-group");
    const zm = el("button", "panel-btn ghost sm", "−");
    zm.type = "button";
    zm.addEventListener("click", () => sendFn("site_zoom_step", { delta_pct: -10 }));
    const zr = el("button", "panel-btn ghost sm", `${zoom}%`);
    zr.type = "button";
    zr.title = "Back to the default zoom";
    zr.disabled = zoom === ((state.siteInfo && state.siteInfo.default_zoom_pct) || 100);
    zr.addEventListener("click", () => sendFn("site_zoom_reset", {}));
    const zp = el("button", "panel-btn ghost sm", "+");
    zp.type = "button";
    zp.addEventListener("click", () => sendFn("site_zoom_step", { delta_pct: 10 }));
    zGrp.append(zm, zr, zp);
    zRow.appendChild(zGrp);
    body.appendChild(zRow);

    const actions = [
      ["Find in page", "⌘F", () => { closeAllFn(); window.LetheChromeOpenFind && window.LetheChromeOpenFind(); }],
      ["Save page as...", "⌘⇧S", () => { sendFn("page_save", {}); closeAllFn(); }],
      ["Print...", "⌘P", () => { sendFn("page_print", {}); closeAllFn(); }],
      ["View page source", "⌥⌘U", () => sendFn("page_view_source", {})],
      ["Share...", "", () => openPanel("share")],
      ["Downloads", "⌘⇧J", () => sendFn("open_panel", { panel: "downloads", section: "toolbar" })],
      ["Toggle Split View", "⌥⌘S", () => { sendFn("split_toggle", {}); closeAllFn(); }],
      ["Picture-in-Picture", "⌥⌘P", () => { sendFn("pip_toggle", {}); closeAllFn(); }],
    ];
    for (const [label, sc, fn] of actions) {
      const btn = el("button", "palette-row", null);
      btn.type = "button";
      btn.append(el("span", "palette-row-title", label), el("span", "palette-shortcut", sc));
      btn.addEventListener("click", fn);
      body.appendChild(btn);
    }
    modal.appendChild(body);
  }

  function renderShare() {
    modal.appendChild(headerRow("Share"));
    const body = el("div", "panel-menu-list");
    const items = [
      ["Copy link", () => sendFn("share_action", { service: "copy_link" })],
      ["Copy as Markdown link", () => sendFn("share_action", { service: "copy_markdown" })],
      ["AirDrop / Finder", () => sendFn("share_action", { service: "airdrop" })],
      ["Mail", () => sendFn("share_action", { service: "mail" })],
      ["Messages", () => sendFn("share_action", { service: "messages" })],
      ["Print...", () => { sendFn("page_print", {}); closeAllFn(); }],
    ];
    for (const [label, fn] of items) {
      const b = el("button", "palette-row", null);
      b.type = "button";
      b.appendChild(el("span", "palette-row-title", label));
      b.addEventListener("click", () => { fn(); closeAllFn(); });
      body.appendChild(b);
    }
    if (activeQrData && activeQrData.path_d) {
      const qrBox = el("div", "qr-box");
      const ns = "http://www.w3.org/2000/svg";
      const svg = document.createElementNS(ns, "svg");
      const sz = activeQrData.size || 21;
      svg.setAttribute("viewBox", `-2 -2 ${sz + 4} ${sz + 4}`);
      svg.setAttribute("class", "qr-svg");
      svg.setAttribute("role", "img");
      svg.setAttribute("aria-label", `QR code for ${activeQrData.url}`);
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", activeQrData.path_d);
      svg.appendChild(p);
      qrBox.appendChild(svg);
      qrBox.appendChild(el("div", "panel-row-sub", activeQrData.url));
      body.appendChild(qrBox);
    }
    modal.appendChild(body);
  }

  const PERMISSION_NAMES = { camera: "camera", microphone: "microphone", location: "location" };

  function siteName(origin) {
    return origin.replace(/^https?:\/\//, "");
  }

  // Closing the dialog any other way than Allow or Block refuses this one request.
  function answerPermission(decision) {
    const req = state.permissionPrompt;
    if (!req) return;
    state.permissionPrompt = null;
    sendFn("permission_prompt_respond", { request_id: req.request_id, decision });
  }

  function renderPermissionPrompt() {
    const req = state.permissionPrompt;
    modal.appendChild(headerRow("Permission request"));
    if (!req) return;
    const body = el("div", "panel-form");
    const what = req.permissions.map((p) => PERMISSION_NAMES[p] || p).join(" and ");
    const where = req.embedded_in ? ` on ${siteName(req.embedded_in)}` : "";
    body.appendChild(el("div", "panel-row-title", `${siteName(req.origin)} wants to use your ${what}${where}`));
    body.appendChild(el("p", "panel-note", "Allow or Block is remembered for this site. Change it any time in Site info."));
    const actions = el("div", "panel-actions");
    const button = (label, kind, decision) => {
      const b = el("button", `panel-btn ${kind}`, label);
      b.type = "button";
      b.addEventListener("click", () => {
        answerPermission(decision);
        closeAllFn();
      });
      return b;
    };
    const block = button("Block", "ghost", "block");
    actions.append(button("Dismiss", "ghost", "ask"), block, button("Allow", "primary", "allow"));
    body.appendChild(actions);
    modal.appendChild(body);
    setTimeout(() => block.focus(), 0);
  }

  // Order from the U-27 design: everyday choices first, what a site may do, then data and tools.
  const SETTINGS_SECTIONS = [
    ["general", "General", "Defaults and startup behavior."],
    ["appearance", "Appearance", "Make Lethe feel like yours."],
    ["sidebar", "Sidebar & Tabs", "How tabs live in the sidebar."],
    ["search", "Search", "Choose how you search from the address bar."],
    ["privacy", "Privacy & Security", "Control what sites can see and keep."],
    ["sites", "Sites", "What each site may use, and how it shows."],
    ["passwords", "Passwords", "Saved sign-ins, kept in the macOS Keychain."],
    ["profiles", "Profiles", "Separate cookies, history and tabs for each context."],
    ["import", "Import", "Bring bookmarks and history from another browser, or a backup."],
    ["downloads", "Downloads", "Where files go and how downloads behave."],
    ["extensions", "Extensions", "Add-ons for Lethe."],
    ["performance", "Performance", "Keep many tabs open and stay light."],
    ["shortcuts", "Shortcuts", "Keyboard shortcuts built into Lethe."],
    ["about", "About", "Lethe Browser."],
  ];

  function renderSettings() {
    const st = state.settingsState;
    const layout = el("div", "settings-layout");
    const nav = el("nav", "settings-nav");
    nav.appendChild(el("div", "settings-nav-title", "Settings"));
    const search = el("input", "panel-input compact settings-search");
    search.type = "search";
    search.placeholder = "Search settings";
    search.setAttribute("aria-label", "Search settings");
    search.value = settingsQuery;
    nav.appendChild(search);
    for (const [id, label] of SETTINGS_SECTIONS) {
      const b = el("button", `panel-nav-item${settingsSection === id ? " active" : ""}`, null);
      b.type = "button";
      b.append(svgIcon(NAV_ICONS[id] || NAV_ICONS.general), el("span", null, label));
      if (id === "extensions") b.appendChild(el("span", "soon-badge", "Soon"));
      b.addEventListener("click", () => {
        settingsSection = id;
        settingsQuery = "";
        if (id === "sites") {
          state.siteDetail = null;
          sendFn("sites_query", {});
        }
        if (id === "import") sendFn("import_sources_query", {});
        if (id === "profiles") {
          state.profileForm = null;
          state.profileDelete = null;
          sendFn("profiles_query", {});
        }
        renderCurrentPanel();
      });
      if (settingsQuery.trim()) b.classList.remove("active");
      nav.appendChild(b);
    }

    const inset = el("div", "settings-inset");
    const content = el("div", "settings-content");
    content.dataset.section = settingsSection;
    const closeBtn = el("button", "icon-btn settings-close", null);
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", "Close panel");
    closeBtn.appendChild(svgIcon(["M18 6 6 18M6 6l12 12"]));
    closeBtn.addEventListener("click", closeAllFn);
    const col = el("div", "settings-column");
    content.appendChild(col);
    inset.append(content, closeBtn);
    layout.append(nav, inset);
    modal.appendChild(layout);
    if (!st) {
      col.appendChild(el("div", "panel-empty", "Loading settings..."));
      return;
    }
    fillSettingsContent(col, st);
    search.addEventListener("focus", () => { settingsSearchFocused = true; });
    search.addEventListener("blur", () => { settingsSearchFocused = false; });
    search.addEventListener("input", () => {
      settingsQuery = search.value;
      for (const b of nav.querySelectorAll(".panel-nav-item")) b.classList.remove("active");
      if (!settingsQuery.trim()) {
        const at = SETTINGS_SECTIONS.findIndex(([id]) => id === settingsSection);
        nav.querySelectorAll(".panel-nav-item")[at]?.classList.add("active");
      }
      content.scrollTop = 0;
      fillSettingsContent(col, st);
    });
    search.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape" && search.value) {
        ev.preventDefault();
        ev.stopPropagation();
        search.value = "";
        search.dispatchEvent(new Event("input"));
      }
    });
    // A switch changed from the results makes Rust send the settings again; keep typing where it was.
    if (settingsSearchFocused) {
      setTimeout(() => {
        search.focus();
        search.setSelectionRange(search.value.length, search.value.length);
      }, 0);
    }
  }

  // One section's rows, written into col.
  function renderSettingsSection(col, id, st) {
    const s = st.settings;
    const patch = (obj) => sendFn("settings_update", { patch: obj });
    if (id === "general") {
      const def = addSection(col, "Default browser");
      def.appendChild(mkRow(
        st.is_default_browser ? "Lethe is your default browser" : "Lethe is not your default browser",
        "Open links from other apps in Lethe.",
        mkButton(st.is_default_browser ? "Default" : "Make default", "primary", () => sendFn("set_default_browser", {})),
      ));
      const start = addSection(col, "On startup");
      start.appendChild(mkRow("When Lethe opens", "Choose what you see first.", mkSelect(
        [["restore", "Continue where I left off"], ["newtab", "Open New Tab"], ["home", "Open home page"]],
        s.general.startup,
        (v) => patch({ general: { startup: v } }),
        "When Lethe opens",
      )));
      const homeInp = el("input", "panel-input compact setting-input");
      homeInp.value = s.general.home_page;
      homeInp.setAttribute("aria-label", "Home page");
      homeInp.addEventListener("change", () => patch({ general: { home_page: homeInp.value } }));
      start.appendChild(mkRow("Home page", "Used when you choose to open the home page.", homeInp));
      start.appendChild(mkRow("Open links in", "Where links from other apps open.", mkSelect(
        [["new_tab", "New tab"], ["current_tab", "Current tab"]],
        s.general.open_links_in,
        (v) => patch({ general: { open_links_in: v } }),
        "Open links in",
      )));
      const lang = addSection(col, "Language");
      lang.appendChild(mkRow("Spell checking", "Underline misspelled words while typing.", mkSwitch(
        s.general.spellcheck,
        (v) => patch({ general: { spellcheck: v } }),
        false,
        "Spell checking",
      )));
      const dev = addSection(col, "Developer");
      dev.appendChild(mkRow("Developer mode", "Inspect pages with the Web Inspector (⌥⌘I). For one run only: open Lethe with --developer.", mkSwitch(
        !!s.general.developer_mode,
        (v) => patch({ general: { developer_mode: v } }),
        false,
        "Developer mode",
      )));
      const help = addSection(col, "Welcome");
      help.appendChild(mkRow("Welcome tour", "Walk through the basics again.", mkButton("Open", "ghost", () => openPanel("onboarding"))));
    } else if (id === "appearance") {
      const info = el("div", "setting-card");
      info.appendChild(mkRow("Lethe is dark only", "There is no light theme. Less to configure, easier on the eyes."));
      col.appendChild(info);
      const addr = addSection(col, "Address bar");
      addr.appendChild(mkRow("Show full URL", "Off shows only the site name until you click the address.", mkSwitch(
        s.appearance.show_full_url !== false,
        (v) => patch({ appearance: { show_full_url: v } }),
        false,
        "Show full URL",
      )));
      const lay = addSection(col, "Layout");
      lay.appendChild(mkRow("Density", "Spacing of tabs and toolbars.", mkSegmented(
        [["comfortable", "Comfortable"], ["compact", "Compact"]],
        s.appearance.density,
        (v) => patch({ appearance: { density: v } }),
        "Density",
      )));
    } else if (id === "privacy") {
      const prot = addSection(col, "Protection");
      prot.appendChild(mkRow("Block trackers and ads", "Stop known cross-site trackers and third-party ads.", mkSwitch(
        s.privacy.content_blocking,
        (v) => patch({ privacy: { content_blocking: v } }),
        false,
        "Block trackers and ads",
      )));
      const yt = mkRow("Block video ads on YouTube", "Skips and hides YouTube's own ads, which the blocker above cannot stop. Works while Block trackers and ads is on.", mkSwitch(
        s.privacy.block_youtube_ads !== false,
        (v) => patch({ privacy: { block_youtube_ads: v } }),
        !s.privacy.content_blocking,
        "Block video ads on YouTube",
      ));
      prot.appendChild(yt);
      prot.appendChild(mkRow("HTTPS-First mode", "Upgrade HTTP connections to HTTPS automatically.", mkSwitch(
        s.privacy.https_first,
        (v) => patch({ privacy: { https_first: v } }),
        false,
        "HTTPS-First mode",
      )));
      const diag = addSection(col, "Diagnostics");
      diag.appendChild(mkRow("Send crash reports", "Helps fix bugs in Lethe.", mkSwitch(
        s.privacy.crash_reports,
        (v) => patch({ privacy: { crash_reports: v } }),
        false,
        "Send crash reports",
      )));
      diag.appendChild(mkRow("Privacy policy", "What Lethe stores and sends.", mkButton(state.showPolicy ? "Hide" : "Read", "ghost", () => {
        state.showPolicy = !state.showPolicy;
        renderCurrentPanel();
      }, "Privacy policy")));
      if (state.showPolicy) diag.appendChild(privacyPolicyBlock());
      const data = addSection(col, "Browsing data");
      data.appendChild(mkRow("Clear browsing data", "History, cookies and cached files.", mkButton("Clear data…", "ghost", () => sendFn("open_panel", { panel: "clear_data" }))));
    } else if (id === "search") {
      const eng = addSection(col, "Default search engine");
      for (const e of st.search_engines) {
        let host = e.url_template;
        try {
          host = new URL(e.url_template.replace("{searchTerms}", "x")).host;
        } catch (_err) {}
        const right = e.is_default
          ? el("span", "setting-value", "Default")
          : mkButton("Set default", "ghost", () => sendFn("search_engine_set_default", { keyword: e.keyword }), `Set ${e.name} as default`);
        const row = mkRow(e.name, host, right);
        row.dataset.engine = e.keyword;
        eng.appendChild(row);
      }
      const add = addSection(col, "Add custom engine");
      const form = el("div", "setting-editor");
      const nIn = el("input", "panel-input");
      nIn.placeholder = "Engine name";
      nIn.setAttribute("aria-label", "Engine name");
      const uIn = el("input", "panel-input");
      uIn.placeholder = "https://example.com/search?q={searchTerms}";
      uIn.setAttribute("aria-label", "Search URL");
      const addB = mkButton("Add engine", "primary sm", () => {
        sendFn("search_engine_add", { name: nIn.value, url_template: uIn.value });
        nIn.value = "";
        uIn.value = "";
      });
      form.append(nIn, uIn, addB);
      add.appendChild(form);
    } else if (id === "sidebar") {
      const side = addSection(col, "Sidebar");
      side.appendChild(mkRow("Auto-hide sidebar", "Slide away when not in use; reveal on hover at the edge.", mkSegmented(
        [["never", "Never"], ["on_hover", "On hover"]],
        s.sidebar.auto_hide,
        (v) => patch({ sidebar: { auto_hide: v } }),
        "Auto-hide sidebar",
        true,
      )));
      const pinned = addSection(col, "Pinned tabs");
      pinned.appendChild(mkRow("Open links in new tab", "A link to another site leaves the pinned page where it is.", mkSwitch(
        s.sidebar.pinned_links_new_tab,
        (v) => patch({ sidebar: { pinned_links_new_tab: v } }),
        false,
        "Open links from pinned tabs in a new tab",
      )));
      const pip = addSection(col, "Picture in Picture");
      pip.appendChild(mkRow("Picture in Picture when switching tabs", "A playing video keeps playing in a small window, and comes back when you return to its tab.", mkSwitch(
        !!s.sidebar.auto_pip,
        (v) => patch({ sidebar: { auto_pip: v } }),
        false,
        "Picture in Picture when switching tabs",
      )));
      const closing = addSection(col, "Closing tabs");
      closing.appendChild(mkRow("When closing the active tab", "Which tab to select next.", mkSelect(
        [["next", "Select tab below"], ["previous", "Select tab above"]],
        s.sidebar.close_behavior === "previous" ? "previous" : "next",
        (v) => patch({ sidebar: { close_behavior: v } }),
        "When closing the active tab",
      )));
      closing.appendChild(mkRow("Confirm before closing multiple tabs", "Ask first when Close others or Close below would close several tabs.", mkSwitch(
        s.sidebar.confirm_close_many_tabs !== false,
        (v) => patch({ sidebar: { confirm_close_many_tabs: v } }),
        false,
        "Confirm before closing multiple tabs",
      )));
      closing.appendChild(mkRow("Archived tabs", "Search and restore tabs that were archived. Nothing is deleted automatically.", mkButton("View archive", "ghost", () => sendFn("open_panel", { panel: "archived_tabs" }))));
    } else if (id === "performance") {
      const perf = s.performance || {};
      const memCard = addSection(col, "Memory saver");
      memCard.appendChild(mkRow(
        "Sleep inactive tabs",
        "Free memory from tabs you are not using. They reload when opened.",
        mkSwitch(perf.sleep_enabled, (v) => patch({ performance: { sleep_enabled: v } }), false, "Sleep inactive tabs"),
      ));
      const minutes = [5, 15, 30, 60, 120, 240];
      const cur = Number(perf.sleep_after_minutes) || 30;
      if (!minutes.includes(cur)) minutes.push(cur);
      minutes.sort((x, y) => x - y);
      const delaySel = mkSelect(
        minutes.map((m) => [m, m < 60 ? `${m} minutes` : m % 60 === 0 ? `${m / 60} hour${m === 60 ? "" : "s"}` : `${m} minutes`]),
        cur,
        (v) => patch({ performance: { sleep_after_minutes: Number(v) } }),
        "Put tabs to sleep after",
      );
      delaySel.disabled = !perf.sleep_enabled;
      memCard.appendChild(mkRow("Put tabs to sleep after", "Time without activity. Beyond 4 tabs awake in the background, older ones sleep after 5 minutes.", delaySel));
      memCard.appendChild(mkRow(
        "Free memory when macOS runs low",
        "Puts the least used background tabs to sleep, even if the timer above is off.",
        mkSwitch(perf.discard_on_pressure, (v) => patch({ performance: { discard_on_pressure: v } }), false, "Free memory when macOS runs low"),
      ));

      const editor = el("div", "setting-editor");
      editor.hidden = true;
      const ta = el("textarea", "panel-input");
      ta.rows = 5;
      ta.placeholder = "One site per line, e.g. music.example.com";
      ta.value = (perf.never_sleep || []).join("\n");
      const saveBtn = mkButton("Save", "primary sm", () => {
        const list = ta.value.split(/[\n,]+/).map((x) => x.trim()).filter(Boolean);
        patch({ performance: { never_sleep: list } });
        editor.hidden = true;
      });
      editor.append(ta, el("div", "setting-row-hint", "A site also covers its subdomains. Invalid entries are dropped."), saveBtn);
      memCard.appendChild(mkRow(
        "Never sleep these sites",
        "Dev servers, music, calls and other long-running pages.",
        mkButton("Manage", "ghost", () => {
          editor.hidden = !editor.hidden;
        }),
      ));
      memCard.appendChild(editor);

      const devCard = addSection(col, "For developers");
      devCard.appendChild(mkRow(
        "Keep localhost tabs awake",
        "Local dev servers and hot reload stay connected.",
        mkSwitch(perf.keep_localhost_awake, (v) => patch({ performance: { keep_localhost_awake: v } }), false, "Keep localhost tabs awake"),
      ));
      devCard.appendChild(mkRow(
        "Show memory usage on tab hover",
        "See which tabs are heavy.",
        mkSwitch(perf.memory_on_hover, (v) => patch({ performance: { memory_on_hover: v } }), false, "Show memory usage on tab hover"),
      ));
      devCard.appendChild(mkRow("Task manager", "Memory and CPU per tab. Shortcut ⇧Esc.", mkButton("Open", "ghost", () => sendFn("open_panel", { panel: "task_manager" }), "Open task manager")));
    } else if (id === "shortcuts") {
      // Every menu-bar shortcut, grouped like the menus (U-11). Shortcuts cannot be changed.
      const groups = [
        ["Windows and tabs", [
          ["New Tab", "⌘T"],
          ["New Window", "⌘N"],
          ["New Private Window", "⌘⇧N"],
          ["Reopen Closed Tab", "⌘⇧T"],
          ["Close Tab", "⌘W"],
          ["Close Window", "⌘⇧W"],
          ["Switch to Tab 1–8", "⌘1–8"],
          ["Last Tab", "⌘9"],
          ["Previous / Next Tab", "⌘⇧[ / ⌘⇧]"],
          ["Show All Tabs", "⌘⇧A"],
          ["Archived Tabs", "⌘⇧E"],
        ]],
        ["Page", [
          ["Open Location", "⌘L"],
          ["Back / Forward", "⌘[ / ⌘]"],
          ["Reload Page", "⌘R"],
          ["Reload Without Cache", "⌘⇧R"],
          ["Stop", "⌘."],
          ["Copy Page Link", "⌘⇧C"],
          ["Find / Next / Previous", "⌘F / ⌘G / ⌘⇧G"],
          ["Zoom In / Out / Actual Size", "⌘+ / ⌘− / ⌘0"],
          ["Save Page As…", "⌘⇧S"],
          ["Print…", "⌘P"],
          ["View Page Source", "⌥⌘U"],
          ["Web Inspector (Developer mode)", "⌥⌘I"],
          ["Picture in Picture", "⌥⌘P"],
        ]],
        ["Lethe", [
          ["Command Palette", "⌘K"],
          ["Hide / Show Sidebar", "⌘S"],
          ["Toggle Split View", "⌥⌘S"],
          ["Show All History", "⌘Y"],
          ["Bookmark This Page", "⌘D"],
          ["Bookmark Manager", "⌥⌘B"],
          ["Downloads", "⌘⇧J"],
          ["Clear Browsing Data…", "⌘⇧⌫"],
          ["Task Manager", "⇧Esc"],
          ["Settings", "⌘,"],
          ["Hide Lethe", "⌘H"],
          ["Quit Lethe", "⌘Q"],
        ]],
      ];
      for (const [title, list] of groups) {
        const card = addSection(col, title);
        for (const [act, key] of list) {
          card.appendChild(mkRow(act, null, el("span", "palette-shortcut", key)));
        }
      }
    } else if (id === "downloads") {
      const where = addSection(col, "Location");
      where.appendChild(mkRow("Download folder", s.downloads.directory, mkButton("Choose…", "ghost", () => sendFn("downloads_choose_folder", {}), "Choose download folder")));
      const beh = addSection(col, "Behavior");
      for (const [key, title, hint] of [
        ["ask_each_time", "Ask where to save each file", "Show a save panel for every download."],
        ["notify_on_complete", "Notify when a download finishes", "Show a notification when a file is done."],
        ["warn_executables", "Warn before opening executable files", "Apps and installers need a second look."],
        ["cleanup_list", "Clean up the downloads list", "Remove finished downloads from the list after 30 days. Files stay where they are."],
      ]) {
        beh.appendChild(mkRow(title, hint, mkSwitch(s.downloads[key], (v) => patch({ downloads: { [key]: v } }), false, title)));
      }
    } else if (id === "sites") {
      renderSitesSection(col, s, patch);
    } else if (id === "import") {
      renderImportSection(col);
    } else if (id === "passwords") {
      const pw = addSection(col, "Saving");
      pw.appendChild(mkRow("Offer to save passwords", "Stored securely on this device.", mkSwitch(
        s.passwords.offer_to_save,
        (v) => patch({ passwords: { offer_to_save: v } }),
        false,
        "Offer to save passwords",
      )));
      const mg = addSection(col, "Saved passwords");
      mg.appendChild(mkRow("Manage passwords", "View, add, edit and delete.", mkButton(
        "Open password manager", "ghost", () => sendFn("open_panel", { panel: "passwords" }),
      )));
      mg.appendChild(mkRow("Import passwords", "From a CSV file exported by another browser or password manager.", mkButton(
        "Choose file…", "ghost", () => sendFn("passwords_import_choose", {}), "Import passwords from a file",
      )));
    } else if (id === "profiles") {
      renderProfilesSection(col);
    } else if (id === "about") {
      const hero = el("div", "about-hero");
      const icon = el("img");
      icon.src = "lethe://ui/lethe-app-icon.svg";
      icon.width = 96;
      icon.height = 96;
      icon.alt = "";
      hero.append(icon, el("div", "about-name", `Lethe Browser v${st.app_version}`), el("div", "settings-sub", "Quiet macOS browser built on WKWebView. Zero telemetry."));
      col.appendChild(hero);
      const built = addSection(col, "Architecture");
      built.appendChild(mkRow("Built with", "Rust · Wry · WebKit (WKWebView) · HTML/CSS interface"));
      const upd = addSection(col, "Updates");
      upd.appendChild(mkRow("Manual update checks", "Opt in. Nothing runs in the background.", mkSwitch(
        s.updates.check_enabled,
        (v) => patch({ updates: { check_enabled: v } }),
        false,
        "Manual update checks",
      )));
      upd.appendChild(mkRow("Check for update", null, mkButton("Check", "primary", () => sendFn("check_for_updates", {}))));
      // FR-SET-13 (Figma "Settings / About"). Nothing is requested until a button is clicked.
      const oss = addSection(col, "Open source");
      const link = (label, url) => mkButton(label, "ghost", () => {
        sendFn("tab_new", { url });
        closeAllFn();
      }, label);
      const report = `${REPO_URL}/issues/new?body=${encodeURIComponent(`Lethe version: ${st.app_version}\n\nWhat happened:\n`)}`;
      oss.appendChild(mkRow("Source code", "Lethe is open source (MPL-2.0) and free for everyone.", link("View code", REPO_URL)));
      oss.appendChild(mkRow("Report a bug", "Opens a new issue with your version attached.", link("Report", report)));
      oss.appendChild(mkRow("Contribute", "Guidelines for code, design and translations.", link("Read guide", `${REPO_URL}/blob/main/CONTRIBUTING.md`)));
      oss.appendChild(mkRow("Platforms", "macOS today. Windows and Linux are planned."));
      oss.appendChild(mkRow("Privacy policy", "What Lethe stores and sends.", mkButton(state.showPolicy ? "Hide" : "Read", "ghost", () => {
        state.showPolicy = !state.showPolicy;
        renderCurrentPanel();
      }, "Privacy policy")));
      if (state.showPolicy) oss.appendChild(privacyPolicyBlock());
      oss.appendChild(mkRow("Open source licenses", "Notices for the code and icons Lethe is built with.", mkButton(state.showLicenses ? "Hide" : "Read", "ghost", () => {
        state.showLicenses = !state.showLicenses;
        if (state.showLicenses && !state.licenses) sendFn("licenses_query");
        renderCurrentPanel();
      }, "Open source licenses")));
      if (state.showLicenses) oss.appendChild(licensesBlock());
    } else {
      const soon = addSection(col, null);
      soon.appendChild(mkRow("Coming in a future milestone", "Extensions are not part of 1.0.0."));
    }
  }

  // U-27: search across every section. Rows that match keep working where they are shown.
  let settingsQuery = "";
  let settingsSearchFocused = false;

  function settingsSearchResults(col, st, query) {
    const q = query.trim().toLowerCase();
    let found = 0;
    for (const [id, label, sub] of SETTINGS_SECTIONS) {
      // Profiles and Extensions hold forms and lists, not settings rows; they match by name only.
      const scratch = el("div");
      if (id !== "profiles" && id !== "extensions") renderSettingsSection(scratch, id, st);
      const sectionHit = label.toLowerCase().includes(q) || sub.toLowerCase().includes(q);
      const rows = [...scratch.querySelectorAll(".setting-row")].filter((row) => {
        const text = row.querySelector(".setting-row-text");
        return text && text.textContent.toLowerCase().includes(q);
      });
      if (!rows.length && !sectionHit) continue;
      found += rows.length || 1;
      const wrap = el("section", "settings-section settings-search-group");
      const head = el("button", "settings-search-head", null);
      head.type = "button";
      head.append(svgIcon(NAV_ICONS[id] || NAV_ICONS.general), el("span", null, label));
      head.setAttribute("aria-label", `Open ${label}`);
      head.addEventListener("click", () => {
        settingsSection = id;
        settingsQuery = "";
        renderCurrentPanel();
      });
      wrap.appendChild(head);
      if (rows.length) {
        const card = el("div", "setting-card");
        for (const row of rows) card.appendChild(row);
        wrap.appendChild(card);
      }
      col.appendChild(wrap);
    }
    if (!found) col.appendChild(el("div", "panel-empty", `No settings match "${query.trim()}".`));
  }

  function fillSettingsContent(col, st) {
    col.replaceChildren();
    if (settingsQuery.trim()) {
      col.appendChild(settingsHeader("Search results", `Settings that match "${settingsQuery.trim()}".`));
      settingsSearchResults(col, st, settingsQuery);
      return;
    }
    const meta = SETTINGS_SECTIONS.find(([id]) => id === settingsSection) || SETTINGS_SECTIONS[0];
    col.appendChild(settingsHeader(meta[1], meta[2]));
    if (st.read_only_schema) {
      col.appendChild(el("div", "panel-warn-box", `Read-only mode: file schema v${st.read_only_schema} is newer than app v1.`));
    }
    renderSettingsSection(col, meta[0], st);
  }

  // The public repository (01 OD-12). Change here if the repository is renamed.
  const REPO_URL = "https://github.com/iarakha/cora";

  // The same text as PRIVACY.md (a lethe-core test keeps the two equal).
  const PRIVACY_POLICY = [
    ["No telemetry", "Lethe collects no usage data and has no telemetry, accounts or advertising."],
    ["Stored on this Mac", "Your history, bookmarks, open tabs, downloads list, settings and cookies stay on this Mac. Pages you visit in a private window are not added to history."],
    ["Saved passwords", "Passwords you save are kept in the macOS Keychain, not in Lethe's files. Lethe asks before saving one, and asks you to confirm it is you before it fills, shows or copies one."],
    ["Network", "Lethe connects to the sites you open, including their icons, and to your search engine when you search. It does not contact any Lethe server. If you turn on update checks, it asks GitHub for the latest release, at most once a day. Pages are shown by Apple's WebKit, whose own safety features, such as fraudulent website warnings, may contact Apple's services."],
    ["Crash reports", "Crash reports are off unless you turn them on. A report holds the Lethe version, the macOS version, the time and where in the code it failed. It never holds page addresses, page content, form data or passwords. Nothing is sent automatically: Lethe prepares an email with the report attached and you decide whether to send it."],
    ["Your control", "You can clear browsing data and saved passwords at any time in Settings."],
  ];

  function privacyPolicyBlock() {
    const box = el("div", "privacy-policy");
    box.setAttribute("tabindex", "0");
    box.setAttribute("aria-label", "Privacy policy");
    for (const [heading, body] of PRIVACY_POLICY) box.append(el("h3", null, heading), el("p", null, body));
    return box;
  }

  function licensesBlock() {
    const box = el("pre", "privacy-policy licenses", state.licenses || "Loading\u2026");
    box.setAttribute("tabindex", "0");
    box.setAttribute("aria-label", "Open source licenses");
    return box;
  }

  // Onboarding (Figma "Onboarding / 1..4"): a full-window page of the symbol, a Lethe Hand title, one choice
  // per step and step dots. No sidebar, no close button; Skip and Start browsing both finish it.
  const ONBOARDING_STEPS = 4;
  function finishOnboarding() {
    sendFn("onboarding_finish", {});
    closeAllFn();
  }

  function startImport(source) {
    state.importState = { source, status: "running", imported: 0, error: null };
    sendFn("bookmarks_import", { source, history: state.importHistory });
    renderCurrentPanel();
  }

  function renderOnboarding() {
    modal.classList.add("panel-onboarding");
    const step = state.onboardingStep;
    const page = el("div", "onb-page");
    const symbol = el("img", `onb-symbol${step === 1 ? " large" : ""}`);
    symbol.src = "lethe://ui/lethe-icon-transparent.svg";
    symbol.alt = "";
    page.appendChild(symbol);

    const title = (text, sub) => {
      const wrap = el("div", "onb-heading");
      wrap.append(el("h2", "onb-title", text), el("div", "onb-sub", sub));
      page.appendChild(wrap);
    };
    const actions = el("div", "onb-actions");
    const next = (label, onClick) => {
      const b = el("button", "panel-btn primary onb-btn", label);
      b.type = "button";
      b.addEventListener("click", onClick);
      return b;
    };
    const plain = (label, onClick) => {
      const b = el("button", "panel-btn onb-plain", label);
      b.type = "button";
      b.addEventListener("click", onClick);
      return b;
    };
    const go = (delta) => {
      state.onboardingStep = Math.max(1, Math.min(ONBOARDING_STEPS, state.onboardingStep + delta));
      if (state.onboardingStep >= 3) sendFn("settings_query", {});
      renderCurrentPanel();
    };

    if (step === 1) {
      title("Welcome to Lethe", "An open-source browser that stays light, even with many tabs.");
      actions.append(plain("Skip", finishOnboarding), next("Get started", () => go(1)));
      page.appendChild(actions);
      page.appendChild(el("div", "onb-note", "Takes about a minute. You can change everything later in Settings."));
    } else if (step === 2 && state.importState) {
      // FR-ONB-02 (Figma "Onboarding / Import progress, done, failed").
      const run = state.importState;
      const source = (state.importSources.find((s) => s.id === run.source) || { name: run.source }).name;
      const leave = () => {
        state.importState = null;
        go(1);
      };
      let detail;
      if (run.status === "running") {
        title(`Importing from ${source}`, "You can keep going. This continues in the background.");
        detail = "Importing…";
        actions.appendChild(next("Continue", leave));
      } else if (run.status === "done") {
        const withHistory = run.history !== null && run.history !== undefined;
        title("Everything is here", `Your ${withHistory ? "bookmarks and history" : "bookmarks"} were imported from ${source}.`);
        detail = `${run.imported} imported${run.already ? ` · ${run.already} already here` : ""}${withHistory ? ` · ${run.history} history entries` : ""}`;
        actions.appendChild(next("Continue", leave));
      } else {
        title("Some items didn’t import", "Nothing in your old browser was changed.");
        detail = `${run.imported ? `${run.imported} imported. ` : "Not imported — "}${run.error}`;
        actions.append(plain("Skip", leave), next("Try again", () => startImport(run.source)));
      }
      const list = el("div", "onb-list");
      list.setAttribute("role", "status");
      const row = el("div", "onb-option onb-static", null);
      row.append(
        el("span", "setting-row-title", "Bookmarks"),
        el("span", `setting-row-hint${run.status === "failed" ? " danger" : ""}`, detail),
      );
      list.appendChild(row);
      page.append(list, actions);
    } else if (step === 2) {
      title("Bring your stuff along", "Import from another browser.");
      const list = el("div", "onb-list");
      list.setAttribute("role", "radiogroup");
      for (const { id, name, detail: hint } of state.importSources) {
        const row = el("button", `onb-option${state.onboardingSource === id ? " active" : ""}`, null);
        row.type = "button";
        row.setAttribute("role", "radio");
        row.setAttribute("aria-checked", state.onboardingSource === id ? "true" : "false");
        const text = el("span", "onb-option-text", null);
        text.append(el("span", "setting-row-title", name), el("span", "setting-row-hint", hint));
        row.append(svgIcon(GLOBE_ICON), text, el("span", "onb-radio", null));
        row.addEventListener("click", () => {
          state.onboardingSource = id;
          renderCurrentPanel();
        });
        list.appendChild(row);
      }
      page.append(list, historyChoice());
      // U-25: passwords come from a file the other browser exports.
      const pwLink = el("button", "panel-btn onb-plain onb-link", "Import passwords from a CSV file…");
      pwLink.type = "button";
      pwLink.addEventListener("click", () => sendFn("passwords_import_choose", {}));
      page.appendChild(pwLink);
      actions.append(
        plain("Skip for now", () => go(1)),
        next("Import", () => {
          const picked = state.importSources.find((s) => s.id === state.onboardingSource);
          startImport(picked && picked.blocked ? "file" : state.onboardingSource);
        }),
      );
      page.appendChild(actions);
    } else if (step === 3) {
      title("Make Lethe yours", "Pick a search engine and set Lethe as your default browser.");
      const st = state.settingsState;
      const wrap = el("div", "onb-list");
      wrap.appendChild(el("div", "panel-group-label", "Default search engine"));
      const engines = st && st.search_engines ? st.search_engines : [];
      if (engines.length === 0) wrap.appendChild(el("div", "onb-note", "Loading search engines…"));
      for (const e of engines) {
        let host = e.url_template;
        try {
          host = new URL(e.url_template.replace("{searchTerms}", "x")).host;
        } catch (_err) {}
        const row = el("button", `onb-option${e.is_default ? " active" : ""}`, null);
        row.type = "button";
        row.setAttribute("role", "radio");
        row.setAttribute("aria-checked", e.is_default ? "true" : "false");
        const text = el("span", "onb-option-text", null);
        text.append(el("span", "setting-row-title", e.name), el("span", "setting-row-hint", host));
        row.append(text, el("span", "onb-radio", null));
        row.addEventListener("click", () => sendFn("search_engine_set_default", { keyword: e.keyword }));
        wrap.appendChild(row);
      }
      const def = el("div", "onb-option onb-static", null);
      const defText = el("span", "onb-option-text", null);
      defText.append(
        el("span", "setting-row-title", "Set Lethe as default browser"),
        el("span", "setting-row-hint", "Open links from other apps in Lethe."),
      );
      const defBtn = el("button", "panel-btn ghost sm", st && st.is_default_browser ? "Default" : "Set default");
      defBtn.type = "button";
      defBtn.addEventListener("click", () => sendFn("set_default_browser", {}));
      def.append(defText, defBtn);
      wrap.appendChild(def);
      page.appendChild(wrap);
      actions.append(plain("Back", () => go(-1)), next("Continue", () => go(1)));
      page.appendChild(actions);
    } else {
      title("Your data stays yours", "Lethe is open source. Crash reports are off unless you turn them on.");
      const st = state.settingsState;
      const list = el("div", "onb-list");
      const row = el("div", "onb-option onb-static", null);
      const text = el("span", "onb-option-text", null);
      text.append(
        el("span", "setting-row-title", "Send crash reports"),
        el("span", "setting-row-hint", "Helps fix bugs. You can change this in Settings."),
      );
      row.append(
        text,
        mkSwitch(
          Boolean(st && st.settings && st.settings.privacy.crash_reports),
          (v) => sendFn("settings_update", { patch: { privacy: { crash_reports: v } } }),
          !st,
          "Send crash reports",
        ),
      );
      list.appendChild(row);
      page.appendChild(list);
      const consent = el("div", "onb-note", "By continuing you accept the open-source license and privacy policy.");
      const read = el("button", "panel-btn onb-plain", state.showPolicy ? "Hide privacy policy" : "Read privacy policy");
      read.type = "button";
      read.setAttribute("aria-expanded", state.showPolicy ? "true" : "false");
      read.addEventListener("click", () => {
        state.showPolicy = !state.showPolicy;
        renderCurrentPanel();
      });
      page.append(consent, read);
      if (state.showPolicy) page.appendChild(privacyPolicyBlock());
      actions.append(plain("Back", () => go(-1)), next("Start browsing", finishOnboarding));
      page.appendChild(actions);
    }

    const dots = el("div", "onb-dots");
    for (let i = 1; i <= ONBOARDING_STEPS; i++) dots.appendChild(el("span", `onb-dot${i === step ? " active" : ""}`, null));
    dots.setAttribute("aria-label", `Step ${step} of ${ONBOARDING_STEPS}`);
    page.appendChild(dots);
    modal.appendChild(page);
  }

  function renderViewSource() {
    const sv = state.sourceViewer || { url: "", source: "" };
    modal.appendChild(headerRow(`Source: ${sv.url}`));
    const pre = el("pre", "source-pre", sv.source);
    modal.appendChild(pre);
  }

  // FR-SEC-08: shown once after a crash when reports are on. Nothing is sent from here.
  function renderCrashReport() {
    dialogHeader("Lethe quit unexpectedly");
    const body = el("div", "panel-form");
    const send = el("button", "panel-btn primary", "Email report");
    send.type = "button";
    send.disabled = !state.crashReport;
    send.addEventListener("click", () => {
      sendFn("crash_report_send", {});
      closeAllFn();
    });
    const discard = el("button", "panel-btn ghost", "Discard");
    discard.type = "button";
    discard.addEventListener("click", () => {
      sendFn("crash_report_discard", {});
      closeAllFn();
    });
    const actions = el("div", "panel-actions");
    actions.append(discard, send);
    body.append(
      el("div", "panel-note", "This report is all that would be attached. A mail draft opens; you decide whether to send it."),
      el("pre", "source-pre", state.crashReport || ""),
      actions,
    );
    modal.appendChild(body);
  }

  // Passwords (FR-SEC-07); Figma "Passwords" and "Dialog / Save, Autofill, Edit password".
  const MASK = "\u2022".repeat(10);

  function renderPasswordRows(list) {
    list.replaceChildren();
    const data = state.passwords;
    const needle = state.passwordSearch.trim().toLowerCase();
    const items = data.items.filter((i) => `${i.site} ${i.username}`.toLowerCase().includes(needle));
    if (!items.length) {
      const why = data.locked
        ? "The system password store is locked or refused access."
        : needle ? "No saved login matches." : "No saved passwords yet.";
      list.appendChild(el("div", "settings-sub", why));
      return;
    }
    const card = addSection(list, "Saved logins");
    for (const item of items) {
      const buttons = el("div", "setting-row-actions");
      buttons.append(
        mkButton("Copy", "ghost", () => sendFn("password_copy", { origin: item.origin, username: item.username }), `Copy password for ${item.site}`),
        mkButton("Edit", "ghost", () => showPasswordDialog(item), `Edit login for ${item.site}`),
      );
      card.appendChild(mkRow(item.site, `${item.username || "No user name"} \u00b7 ${MASK}`, buttons));
    }
  }

  function renderPasswords() {
    const col = pageShell("Passwords", null);
    col.appendChild(el("div", "settings-sub", "Saved securely on this device. Lethe asks you to confirm before showing a password."));
    const data = state.passwords;
    if (!data) return;
    const list = el("div", null);
    const search = pageSearch("Search passwords", state.passwordSearch, "Search passwords", (value) => {
      state.passwordSearch = value;
      renderPasswordRows(list);
    });
    col.append(search.wrap, list);
    renderPasswordRows(list);
    if (data.never.length) {
      const card = addSection(col, "Never saved");
      for (const origin of data.never) {
        const site = origin.replace(/^[a-z]+:\/\//, "");
        card.appendChild(mkRow(site, null, mkButton("Remove", "ghost", () => sendFn("password_never_remove", { origin }), `Ask again for ${site}`)));
      }
    }
    const add = mkButton("Add password", "secondary", () => showPasswordDialog(null));
    add.disabled = data.locked;
    const imp = mkButton("Import passwords…", "secondary", () => sendFn("passwords_import_choose", {}));
    imp.disabled = data.locked;
    const buttons = el("div", "page-buttons");
    buttons.append(add, imp);
    col.appendChild(buttons);
  }

  // U-25: what a CSV export holds, then what was saved, then a push to delete the file.
  function plural(n, one, many) {
    return `${n} ${n === 1 ? one : many}`;
  }

  function showPasswordImportDialog(ev) {
    if (ev.stage === "preview") {
      const parts = [`${ev.file}: ${plural(ev.count, "password", "passwords")}`];
      if (ev.existing) parts.push(`${ev.existing} already saved stay as they are`);
      if (ev.skipped) parts.push(`${plural(ev.skipped, "row", "rows")} without a secure address or a password are left out`);
      if (!ev.count) {
        const dlg = showDialog({
          title: "Nothing to import",
          note: parts.join(". ") + ".",
          onCancel: () => sendFn("passwords_import_cancel", {}),
          actions: [mkButton("Close", "primary", () => dlg.cancel())],
        });
        return;
      }
      const dlg = showDialog({
        title: "Import passwords?",
        note: parts.join(". ") + ". They are saved securely on this device.",
        onCancel: () => sendFn("passwords_import_cancel", {}),
        actions: [
          mkButton("Cancel", "secondary", () => dlg.cancel()),
          mkButton(`Import ${ev.count - ev.existing || ""}`.trim(), "primary", () => {
            closeDialog();
            sendFn("passwords_import_confirm", {});
          }),
        ],
      });
      return;
    }
    if (ev.stage === "failed") {
      const dlg = showDialog({
        title: "Passwords not imported",
        note: ev.error || "Nothing was saved.",
        actions: [mkButton("Close", "primary", () => dlg.cancel())],
      });
      return;
    }
    if (ev.stage === "trashed") {
      const dlg = showDialog({
        title: ev.trashed ? "Moved to the Trash" : "Still in its folder",
        note: ev.trashed
          ? `${ev.file} is in the Trash. Empty the Trash to remove it for good.`
          : `${ev.error || "It could not be moved."} Delete ${ev.file} yourself: it holds your passwords in plain text.`,
        actions: ev.trashed
          ? [mkButton("Done", "primary", () => dlg.cancel())]
          : [
              mkButton("Show in Finder", "secondary", () => sendFn("passwords_import_reveal", {})),
              mkButton("Done", "primary", () => dlg.cancel()),
            ],
      });
      return;
    }
    const lines = [`${plural(ev.added, "password", "passwords")} saved to this device`];
    if (ev.existing) lines.push(`${ev.existing} already saved stayed as they were`);
    if (ev.failed) lines.push(`${ev.failed} could not be saved${ev.error ? ` (${ev.error})` : ""}`);
    const warn = el("div", "panel-warn-box", `${ev.file} still holds every password in plain text. Delete it now.`);
    const dlg = showDialog({
      title: "Passwords imported",
      note: lines.join(". ") + ".",
      body: warn,
      actions: [
        mkButton("Show in Finder", "secondary", () => sendFn("passwords_import_reveal", {})),
        mkButton("Move to Trash", "danger", () => {
          closeDialog();
          sendFn("passwords_import_trash", {});
        }),
        mkButton("Done", "primary", () => dlg.cancel()),
      ],
    });
  }

  function showPasswordDialog(item) {
    const field = (label, value, type) => {
      const input = el("input", "panel-input");
      input.type = type || "text";
      input.value = value;
      input.placeholder = label;
      input.spellcheck = false;
      input.autocapitalize = "off";
      input.setAttribute("aria-label", label);
      return input;
    };
    const site = field("Site", item ? item.site : "");
    const username = field("Username", item ? item.username : "");
    const password = field("Password", "", "password");
    if (item) password.placeholder = MASK;
    const sync = () => {
      save.disabled = !site.value.trim() || (!item && !password.value);
    };
    const show = mkButton("Show", "ghost", () => {
      if (password.type === "text") {
        password.type = "password";
        show.textContent = "Show";
      } else if (item && !password.value) {
        sendFn("password_reveal", { origin: item.origin, username: item.username });
      } else {
        password.type = "text";
        show.textContent = "Hide";
      }
    }, "Show or hide the password");
    const passwordRow = el("div", "dlg-row");
    passwordRow.append(password, show);
    const body = el("div", "dlg-body");
    body.append(site, username, passwordRow);
    const done = () => {
      state.passwordEdit = null;
      closeDialog();
    };
    const save = mkButton("Save", "primary", () => {
      sendFn("password_put", {
        original_origin: item ? item.origin : null,
        original_username: item ? item.username : null,
        site: site.value.trim(),
        username: username.value,
        password: password.value || null,
      });
      done();
    });
    for (const input of [site, password]) input.addEventListener("input", sync);
    sync();
    const actions = [mkButton("Cancel", "secondary", () => dlg.cancel()), save];
    if (item) actions.unshift(mkButton("Delete", "danger", () => showPasswordDelete(item)));
    const dlg = showDialog({
      title: item ? "Edit password" : "Add password",
      note: "Changes are saved securely on this device.",
      body,
      actions,
      onCancel: () => {
        state.passwordEdit = null;
      },
    });
    state.passwordEdit = item && {
      origin: item.origin,
      username: item.username,
      reveal: (value) => {
        password.value = value;
        password.type = "text";
        show.textContent = "Hide";
      },
    };
    setTimeout(() => (item ? username : site).focus(), 0);
  }

  function showPasswordDelete(item) {
    state.passwordEdit = null;
    const dlg = showDialog({
      title: "Delete password?",
      note: `The login for ${item.site} is removed from this Mac. This cannot be undone.`,
      actions: [
        mkButton("Cancel", "secondary", () => dlg.cancel()),
        mkButton("Delete password", "danger", () => {
          closeDialog();
          sendFn("password_delete", { origin: item.origin, username: item.username });
        }),
      ],
    });
  }

  function renderPasswordSave() {
    const offer = state.passwordOffer;
    if (!offer) return;
    dialogHeader(`${offer.update ? "Update" : "Save"} password for ${offer.site}?`);
    const decide = (choice) => {
      state.passwordOffer = null;
      sendFn("password_save_decide", { choice });
      closeAllFn();
    };
    const body = el("div", "panel-form");
    const card = el("div", "setting-card");
    card.append(
      mkRow("Username", null, el("span", "setting-value", offer.username || "None")),
      mkRow("Password", null, el("span", "setting-value", MASK)),
    );
    const actions = el("div", "panel-actions");
    actions.append(
      mkButton("Never", "ghost", () => decide("never")),
      mkButton("Not now", "ghost", () => decide("not_now")),
      mkButton(offer.update ? "Update" : "Save", "primary", () => decide("save")),
    );
    body.append(el("div", "panel-note", "Saved securely on this device."), card, actions);
    modal.appendChild(body);
  }

  function renderPasswordFill() {
    const found = state.passwordAccounts;
    if (!found) return;
    dialogHeader("Saved passwords");
    const body = el("div", "panel-form");
    const card = el("div", "setting-card");
    card.setAttribute("role", "radiogroup");
    card.setAttribute("aria-label", "Account");
    let chosen = found.accounts[0];
    for (const account of found.accounts) {
      const radio = document.createElement("input");
      radio.type = "radio";
      radio.name = "password-account";
      radio.checked = account === chosen;
      radio.setAttribute("aria-label", account || "No user name");
      radio.addEventListener("change", () => {
        chosen = account;
      });
      card.appendChild(mkRow(account || "No user name", found.site, radio));
    }
    const actions = el("div", "panel-actions");
    actions.append(
      mkButton("Manage passwords", "ghost", () => sendFn("open_panel", { panel: "passwords" })),
      mkButton("Fill", "primary", () => {
        sendFn("password_fill", { username: chosen });
        closeAllFn();
      }),
    );
    body.append(
      el("div", "panel-note", "Choose an account to fill. You may be asked to confirm it\u2019s you."),
      card,
      actions,
    );
    modal.appendChild(body);
  }

  function renderCurrentPanel() {
    if (!currentPanel) return;
    // A changed setting redraws the page; the section stays scrolled where it was.
    const scrolled = modal.querySelector(".settings-content");
    const keep = scrolled && scrolled.dataset.section === settingsSection ? scrolled.scrollTop : 0;
    const page = modal.querySelector(".page-scroll");
    const keepPage = page && page.dataset.panel === currentPanel ? page.scrollTop : 0;
    modal.replaceChildren();
    if (currentPanel === "add_bookmark") renderAddBookmark();
    else if (currentPanel === "history") renderHistory();
    else if (currentPanel === "archived_tabs") renderArchivedTabs();
    else if (currentPanel === "task_manager") renderTaskManager();
    else if (currentPanel === "crash_report") renderCrashReport();
    else if (currentPanel === "passwords") renderPasswords();
    else if (currentPanel === "password_save") renderPasswordSave();
    else if (currentPanel === "password_fill") renderPasswordFill();
    else if (currentPanel === "bookmarks") renderBookmarks();
    else if (currentPanel === "clear_data") renderClearData();
    else if (currentPanel === "close_tabs") renderCloseTabs();
    else if (currentPanel === "downloads") renderDownloads();
    else if (currentPanel === "site_info") renderSiteInfo();
    else if (currentPanel === "page_actions") renderPageActions();
    else if (currentPanel === "share") renderShare();
    else if (currentPanel === "permission_prompt") renderPermissionPrompt();
    else if (currentPanel === "settings") renderSettings();
    else if (currentPanel === "onboarding") renderOnboarding();
    else if (currentPanel === "profile_menu") renderProfileMenuPanel();
    else if (currentPanel === "view_source") renderViewSource();
    const next = keep && modal.querySelector(".settings-content");
    if (next) next.scrollTop = keep;
    const nextPage = keepPage && modal.querySelector(".page-scroll");
    if (nextPage) nextPage.scrollTop = keepPage;
  }

  overlay.addEventListener("click", (ev) => {
    if (ev.target === overlay) closeAllFn();
  });

  if (splitBar) {
    splitBar.addEventListener("click", (ev) => {
      const btn = ev.target.closest("button");
      if (!btn) return;
      if (btn.dataset.pane) {
        sendFn("split_focus_pane", { pane: Number(btn.dataset.pane) });
      } else if (btn.id === "btn-split-close") {
        sendFn("split_toggle", {});
      }
    });
  }

  window.LethePanels = {
    init(cfg) {
      sendFn = cfg.send;
      initProfileChip();
      getActiveUrl = cfg.getActiveUrl;
      getActiveTitle = cfg.getActiveTitle;
      closeAllFn = cfg.closeAll;
    },
    openPanel,
    closePanel,
    isOpen: () => !overlay.hidden,
    handleEvent(ev) {
      if (ev.type === "sites_list") {
        state.sites = ev.sites || [];
        if (currentPanel === "settings" && (settingsSection === "sites" || settingsQuery.trim())) renderCurrentPanel();
        return;
      }
      if (ev.type === "data_overview") {
        state.data = { cache_bytes: ev.cache_bytes, site_bytes: ev.site_bytes, sites: ev.sites || [] };
        if (currentPanel === "clear_data") {
          const searching = document.activeElement?.id === "data-site-search";
          renderCurrentPanel();
          if (searching) document.getElementById("data-site-search")?.focus();
        }
        return true;
      }
      if (ev.type === "history_list") {
        state.history = ev.entries || [];
        if (currentPanel === "history") {
          const known = new Set(state.history.map((item) => item.id));
          for (const id of state.historySelected) if (!known.has(id)) state.historySelected.delete(id);
          renderSelection();
          const rows = document.getElementById("history-rows");
          if (rows) renderHistoryRows(rows);
          else renderCurrentPanel();
        }
        return true;
      }
      if (ev.type === "close_tabs_confirm") {
        state.closeTabs = { action: ev.action, tab: ev.tab, count: ev.count };
        return true;
      }
      if (ev.type === "profiles") {
        state.profiles = { list: ev.profiles || [], supported: ev.supported !== false };
        renderProfileChip();
        if (currentPanel === "settings" && settingsSection === "profiles") renderCurrentPanel();
        return true;
      }
      if (ev.type === "passwords") {
        state.passwords = ev;
        if (currentPanel === "passwords") renderCurrentPanel();
        return true;
      }
      if (ev.type === "password_import") {
        showPasswordImportDialog(ev);
        return true;
      }
      if (ev.type === "password_save_offer") {
        state.passwordOffer = ev;
        if (currentPanel === "password_save") renderCurrentPanel();
        return true;
      }
      if (ev.type === "password_accounts") {
        state.passwordAccounts = ev;
        if (currentPanel === "password_fill") renderCurrentPanel();
        return true;
      }
      if (ev.type === "password_revealed") {
        const edit = state.passwordEdit;
        if (edit && edit.origin === ev.origin && edit.username === ev.username) edit.reveal(ev.password);
        return true;
      }
      if (ev.type === "crash_report") {
        state.crashReport = ev.text;
        if (currentPanel === "crash_report") renderCurrentPanel();
        return true;
      }
      if (ev.type === "task_stats") {
        state.taskStats = ev;
        if (currentPanel === "task_manager") {
          const scroll = modal.querySelector(".page-scroll");
          const top = scroll ? scroll.scrollTop : 0;
          renderCurrentPanel();
          const next = modal.querySelector(".page-scroll");
          if (next) next.scrollTop = top;
        }
        return true;
      }
      if (ev.type === "import_sources") {
        state.importSources = ev.sources || [];
        state.importCurrent = ev.current || "";
        state.importRoom = ev.room || 0;
        if (!state.importSources.some((s) => s.id === state.onboardingSource)) {
          state.onboardingSource = state.importSources[0]?.id || "file";
        }
        if (currentPanel === "onboarding" || currentPanel === "bookmarks") renderCurrentPanel();
        if (currentPanel === "settings" && settingsSection === "import" && !settingsQuery.trim()) renderCurrentPanel();
        return true;
      }
      // Coming back from the macOS default-browser dialog: ask again.
      if (ev.type === "window_focus") {
        const asks = (currentPanel === "settings" && settingsSection === "general") || currentPanel === "onboarding";
        if (ev.active && asks) sendFn("settings_query", {});
        return false;
      }
      if (ev.type === "import_result") {
        if (ev.cancelled) {
          state.importState = null;
          if (currentPanel === "onboarding" || (currentPanel === "settings" && settingsSection === "import")) renderCurrentPanel();
          return true;
        }
        if (state.importState && state.importState.source === ev.source) {
          state.importState = {
            source: ev.source,
            status: ev.error ? "failed" : "done",
            imported: ev.imported,
            already: ev.already,
            history: ev.history,
            error: ev.error,
          };
          if (currentPanel === "onboarding" || (currentPanel === "settings" && settingsSection === "import")) renderCurrentPanel();
        }
        return true;
      }
      if (ev.type === "archived_tabs") {
        state.archived = { items: ev.items || [], total: ev.total || 0 };
        if (currentPanel === "archived_tabs") {
          const rows = document.getElementById("archived-rows");
          if (rows) renderArchivedRows(rows);
          else renderCurrentPanel();
        }
        return true;
      }
      if (ev.type === "bookmark_status") {
        state.bookmarkStatus = ev;
        if (btnBookmark) btnBookmark.classList.toggle("active", Boolean(ev.bookmarked));
        if (currentPanel === "add_bookmark") renderCurrentPanel();
        return true;
      }
      if (ev.type === "bookmarks_data") {
        state.bookmarksData = ev;
        if (selectedFolderId !== null && !ev.folders.some((f) => f.id === selectedFolderId)) selectedFolderId = null;
        if (currentPanel === "bookmarks") {
          const nav = document.getElementById("bkm-folders-nav");
          const rows = document.getElementById("bookmarks-rows");
          if (nav && rows) renderBookmarksNavAndRows(nav, rows);
          else renderCurrentPanel();
        }
        return true;
      }
      if (ev.type === "download_progress") {
        updateDownloadProgress(ev.items || []);
        return true;
      }
      if (ev.type === "downloads_list") {
        state.downloads = ev.items || [];
        if (currentPanel === "downloads") renderCurrentPanel();
        return true;
      }
      if (ev.type === "executable_download_prompt") {
        state.execPrompt = ev;
        if (currentPanel === "downloads") renderCurrentPanel();
        else openPanel("downloads");
        return true;
      }
      if (ev.type === "site_info") {
        state.siteInfo = ev;
        if (currentPanel === "site_info" || currentPanel === "page_actions") renderCurrentPanel();
        return true;
      }
      if (ev.type === "licenses") {
        state.licenses = ev.text;
        if (currentPanel === "settings" && state.showLicenses) renderCurrentPanel();
        return true;
      }
      if (ev.type === "settings_state") {
        state.settingsState = ev;
        if (ev.settings && ev.settings.appearance && ev.settings.appearance.density) {
          document.body.dataset.density = ev.settings.appearance.density;
        }
        if (currentPanel === "settings" || currentPanel === "onboarding") renderCurrentPanel();
        return true;
      }
      if (ev.type === "permission_prompt_cancel") {
        if (currentPanel === "permission_prompt" && state.permissionPrompt?.request_id === ev.request_id) {
          state.permissionPrompt = null;
          closeAllFn();
        }
        return true;
      }
      if (ev.type === "permission_prompt") {
        state.permissionPrompt = ev;
        openPanel("permission_prompt");
        return true;
      }
      if (ev.type === "open_panel") {
        openPanel(ev.panel, ev.section || undefined);
        return true;
      }
      if (ev.type === "share_qr_code") {
        activeQrData = ev;
        if (currentPanel === "share") renderCurrentPanel();
        return true;
      }
      if (ev.type === "private_mode") {
        document.body.dataset.private = ev.private ? "true" : "false";
        if (privateBanner) privateBanner.hidden = !ev.private;
        return true;
      }
      if (ev.type === "split_state") {
        state.splitState = ev;
        if (splitBar) {
          splitBar.hidden = !ev.active;
          const p1 = splitBar.querySelector('[data-pane="1"]');
          const p2 = splitBar.querySelector('[data-pane="2"]');
          const evBtn = document.getElementById("btn-split-even");
          if (p1) p1.classList.toggle("active", ev.focused_pane === 1);
          if (p2) {
            p2.classList.toggle("active", ev.focused_pane === 2);
            p2.textContent = ev.secondary_title ? `Pane 2: ${ev.secondary_title}` : "Pane 2";
          }
          if (evBtn) evBtn.textContent = `${ev.ratio_pct || 50}%`;
        }
        return true;
      }
      if (ev.type === "page_source") {
        window.LethePanels.showSource(ev.url || "", ev.source || "");
        return true;
      }
      return false;
    },
    showSource(url, source) {
      state.sourceViewer = { url, source };
      openPanel("view_source");
    },
  };
})();
