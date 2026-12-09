(() => {
  const overlay = document.getElementById("panel-overlay");
  const modal = document.getElementById("panel-modal");
  const toastStack = document.getElementById("toast-stack");
  const hoverPill = document.getElementById("hover-url-pill");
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
    historyQuery: "",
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
    settingsState: null,
    permissionPrompt: null,
    sourceViewer: null,
    execPrompt: null,
    splitState: { active: false, ratio_pct: 50, focused_pane: 1 },
    onboardingStep: 1,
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

  function showToast(level, message, detail) {
    toastStack.hidden = false;
    while (toastStack.children.length >= 3) {
      toastStack.lastElementChild.remove();
    }
    const li = el("li", `toast-item toast-${level || "info"}`);
    const body = el("div", "toast-body");
    body.appendChild(el("div", "toast-msg", message));
    if (detail) {
      body.appendChild(el("div", "toast-detail", detail));
    }
    const closeBtn = el("button", "icon-btn sm", "×");
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", "Dismiss notification");
    closeBtn.addEventListener("click", () => {
      li.remove();
      if (toastStack.children.length === 0) toastStack.hidden = true;
    });
    li.append(body, closeBtn);
    toastStack.prepend(li);

    if (level === "success" || level === "info") {
      let timer = setTimeout(() => {
        li.remove();
        if (toastStack.children.length === 0) toastStack.hidden = true;
      }, 4000);
      li.addEventListener("mouseenter", () => {
        clearTimeout(timer);
      });
      li.addEventListener("mouseleave", () => {
        timer = setTimeout(() => {
          li.remove();
          if (toastStack.children.length === 0) toastStack.hidden = true;
        }, 2000);
      });
    }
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

  function openPanel(name, section) {
    currentPanel = name;
    if (section === "profiles_new") {
      settingsSection = "profiles";
      state.profileForm = { name: "", copy: false };
    } else if (section) {
      settingsSection = section;
    }
    if (name === "onboarding") state.onboardingStep = 1;
    if (name === "history") state.historyQuery = "";
    if (name === "archived_tabs") state.archivedQuery = "";
    if (name === "bookmarks") state.bookmarksQuery = "";
    modal.className = `panel-modal panel-size-${panelSizeClass(name)}`;
    overlay.hidden = false;
    renderCurrentPanel();
    if (name === "history") sendFn("history_query", { query: "" });
    if (name === "archived_tabs") sendFn("archived_tabs_query", { query: "" });
    if (name === "bookmarks") sendFn("bookmarks_query", { folder_id: selectedFolderId, query: "" });
    if (name === "downloads") sendFn("downloads_query", {});
    if (name === "site_info") sendFn("site_info_query", {});
    if (name === "settings") sendFn("settings_query", {});
    if (name === "settings" && settingsSection === "profiles") sendFn("profiles_query", {});
    if (name === "share") sendFn("share_action", { service: "qr" });
  }

  function panelSizeClass(name) {
    if (name === "settings" || name === "bookmarks" || name === "history" || name === "archived_tabs" || name === "view_source") {
      return "wide";
    }
    if (name === "onboarding") return "medium";
    return "compact";
  }

  function closePanel() {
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

  function renderAddBookmark() {
    const bs = state.bookmarkStatus;
    const url = (bs.bookmark && bs.bookmark.url) || getActiveUrl();
    const curTitle = (bs.bookmark && bs.bookmark.title) || getActiveTitle() || url;
    modal.appendChild(headerRow(bs.bookmarked ? "Edit bookmark" : "Bookmark this page"));

    const form = el("form", "panel-form");
    const lTitle = el("label", "field-label", "Name");
    const iTitle = el("input", "panel-input");
    iTitle.value = curTitle;
    lTitle.appendChild(iTitle);

    const lFolder = el("label", "field-label", "Folder");
    const sel = el("select", "panel-input");
    for (const f of bs.folders || []) {
      const opt = el("option", null, f.name);
      opt.value = String(f.id);
      if (bs.bookmark && bs.bookmark.folder_id === f.id) opt.selected = true;
      sel.appendChild(opt);
    }
    lFolder.appendChild(sel);

    const lNewFolder = el("label", "field-label", "Or create new folder");
    const iNewFolder = el("input", "panel-input");
    iNewFolder.placeholder = "Optional folder name";
    lNewFolder.appendChild(iNewFolder);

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
      const folderId = sel.value ? Number(sel.value) : null;
      const newFolder = iNewFolder.value.trim() || null;
      sendFn("bookmark_save", { title, url, folder_id: folderId, new_folder: newFolder });
      closeAllFn();
    });
    modal.appendChild(form);
    setTimeout(() => {
      iTitle.focus();
      iTitle.select();
    }, 0);
  }

  function renderHistoryRows(list) {
    if (!list) return;
    list.replaceChildren();
    if (state.history.length === 0) {
      list.appendChild(el("div", "panel-empty", "No matching history"));
    } else {
      let lastGroup = null;
      for (const item of state.history) {
        const grp = formatDayGroup(item.visited_at);
        if (grp !== lastGroup) {
          lastGroup = grp;
          list.appendChild(el("div", "panel-group-label", grp));
        }
        const row = el("div", "panel-list-row");
        const main = el("button", "panel-list-main", null);
        main.type = "button";
        main.append(
          el("span", "panel-row-title", item.title || item.url),
          el("span", "panel-row-sub", item.url),
        );
        main.addEventListener("click", () => {
          sendFn("navigate", { input: item.url });
          closeAllFn();
        });
        const del = el("button", "icon-btn sm", null);
        del.type = "button";
        del.setAttribute("aria-label", `Remove ${item.title || item.url} from history`);
        del.appendChild(svgIcon(["M18 6 6 18M6 6l12 12"]));
        del.addEventListener("click", () => sendFn("history_delete", { id: item.id }));
        row.append(main, del);
        list.appendChild(row);
      }
    }
  }

  function renderHistory() {
    const clearBtn = el("button", "panel-btn ghost sm", "Clear data...");
    clearBtn.type = "button";
    clearBtn.addEventListener("click", () => openPanel("clear_data"));
    modal.appendChild(headerRow("History", clearBtn));

    const search = el("input", "panel-input");
    search.placeholder = "Search history...";
    search.value = state.historyQuery;
    search.setAttribute("aria-label", "Search history");
    search.addEventListener("input", () => {
      state.historyQuery = search.value;
      sendFn("history_query", { query: search.value });
    });
    const wrap = el("div", "panel-body-col");
    wrap.appendChild(search);

    const list = el("div", "panel-scroll");
    list.id = "history-rows";
    renderHistoryRows(list);
    wrap.appendChild(list);
    modal.appendChild(wrap);
    setTimeout(() => search.focus(), 0);
  }

  // ---- Profile chip and switcher in the sidebar footer (T-309) ----
  const PROFILE_COLORS = ["#f4f4f5", "#9aa8ff", "#e7c58a", "#8fd3b6", "#e59ab5", "#a3d2f0"];
  const SVG_NS = "http://www.w3.org/2000/svg";

  function profileColor(p) {
    if (p.is_default) return PROFILE_COLORS[0];
    let h = 0;
    for (const c of p.id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
    return PROFILE_COLORS[1 + (h % (PROFILE_COLORS.length - 1))];
  }

  function profileAvatar(p, large) {
    const a = el("span", `profile-avatar${large ? " large" : ""}`, (p.name.trim()[0] || "?").toUpperCase());
    a.style.background = profileColor(p);
    a.setAttribute("aria-hidden", "true");
    return a;
  }

  function svgIcon(paths) {
    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    for (const d of paths) {
      const p = document.createElementNS(SVG_NS, "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    return svg;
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
        closeProfilePopover(false);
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
        closeProfilePopover(false);
        sendFn("open_panel", { panel: "settings", section });
      });
      rows.push(b);
    }
    rows.push(el("div", "profile-popover-sep"));
    rows.push(el("div", "profile-popover-note", "Switching restarts Lethe and reopens that profile\u2019s tabs."));
    pop.replaceChildren(...rows);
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

  function renderProfilesSection(col) {
    const { list, supported } = state.profiles;
    col.appendChild(el(
      "div",
      "panel-row-sub",
      "Each profile has its own sign-ins, cookies, history and tabs. Switching restarts Lethe.",
    ));
    if (!supported) {
      col.appendChild(el("div", "panel-warn-box", "Separate profiles need macOS 14 or later."));
    }
    for (const p of list) {
      const row = el("div", "panel-list-row");
      const main = el("div", "panel-list-main", null);
      main.append(
        el("span", "panel-row-title", p.name),
        el("span", "panel-row-sub", p.is_active ? "Active profile" : p.is_default ? "Default profile" : "Profile"),
      );
      row.appendChild(main);
      if (!p.is_active) {
        const sw = el("button", "panel-btn ghost sm", "Switch");
        sw.type = "button";
        sw.setAttribute("aria-label", `Switch to ${p.name}`);
        sw.addEventListener("click", () => sendFn("profile_switch", { id: p.id }));
        row.appendChild(sw);
        if (!p.is_default) {
          const del = el("button", "panel-btn danger sm", "Delete");
          del.type = "button";
          del.setAttribute("aria-label", `Delete ${p.name}`);
          del.addEventListener("click", () => {
            state.profileDelete = p.id;
            renderCurrentPanel();
          });
          row.appendChild(del);
        }
      }
      col.appendChild(row);
      if (state.profileDelete === p.id) {
        const box = el("div", "panel-warn-box");
        box.appendChild(el(
          "div",
          null,
          `Delete "${p.name}"? Its sign-ins, cookies, history, bookmarks and tabs are removed and cannot be recovered.`,
        ));
        const actions = el("div", "panel-actions");
        const cancel = el("button", "panel-btn ghost sm", "Cancel");
        cancel.type = "button";
        cancel.addEventListener("click", () => {
          state.profileDelete = null;
          renderCurrentPanel();
        });
        const yes = el("button", "panel-btn danger sm", "Delete profile");
        yes.type = "button";
        yes.addEventListener("click", () => {
          state.profileDelete = null;
          sendFn("profile_delete", { id: p.id, confirmed: true });
          renderCurrentPanel();
        });
        actions.append(cancel, yes);
        box.appendChild(actions);
        col.appendChild(box);
      }
    }
    if (state.profileForm) {
      const form = el("div", "panel-form-box");
      const name = el("input", "panel-input");
      name.placeholder = "Profile name";
      name.maxLength = 40;
      name.value = state.profileForm.name;
      name.setAttribute("aria-label", "Profile name");
      name.addEventListener("input", () => {
        state.profileForm.name = name.value;
      });
      const copyLbl = el("label", "panel-check");
      const copy = document.createElement("input");
      copy.type = "checkbox";
      copy.checked = state.profileForm.copy;
      copy.addEventListener("change", () => {
        state.profileForm.copy = copy.checked;
      });
      copyLbl.append(copy, el("span", null, "Copy bookmarks from this profile"));
      const actions = el("div", "panel-actions");
      const cancel = el("button", "panel-btn ghost sm", "Cancel");
      cancel.type = "button";
      cancel.addEventListener("click", () => {
        state.profileForm = null;
        renderCurrentPanel();
      });
      const create = el("button", "panel-btn primary sm", "Create profile");
      create.type = "button";
      create.addEventListener("click", () => {
        const value = state.profileForm.name.trim();
        if (!value) return;
        sendFn("profile_create", { name: value, copy_bookmarks: state.profileForm.copy });
        state.profileForm = null;
        renderCurrentPanel();
      });
      actions.append(cancel, create);
      form.append(name, copyLbl, actions);
      col.appendChild(form);
      setTimeout(() => name.focus(), 0);
    } else {
      const add = el("button", "panel-btn ghost sm", "New profile...");
      add.type = "button";
      add.disabled = !supported;
      add.addEventListener("click", () => {
        state.profileForm = { name: "", copy: false };
        renderCurrentPanel();
      });
      col.appendChild(add);
    }
    // Backup (FR-SET-12): bookmarks as HTML and settings; never passwords or cookies.
    col.appendChild(el("div", "field-label", "Backup"));
    const backupRows = [
      ["Export data", "Bookmarks (HTML) and settings, saved to a folder you choose.", "Export\u2026", "backup_export"],
      ["Import data", "From a bookmarks HTML file or a settings backup.", "Import\u2026", "backup_import"],
    ];
    for (const [title, hint, label, cmd] of backupRows) {
      const row = el("div", "panel-list-row");
      const main = el("div", "panel-list-main", null);
      main.append(el("span", "panel-row-title", title), el("span", "panel-row-sub", hint));
      const btn = el("button", "panel-btn ghost sm", label);
      btn.type = "button";
      btn.setAttribute("aria-label", title);
      btn.addEventListener("click", () => sendFn(cmd, {}));
      row.append(main, btn);
      col.appendChild(row);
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
    for (const item of items) {
      const row = el("div", "panel-list-row");
      const main = el("div", "panel-list-main", null);
      main.append(
        el("span", "panel-row-title", item.title || item.url),
        el("span", "panel-row-sub", `${item.url}  ·  Archived ${formatDayGroup(item.archived_at)}`),
      );
      const restore = el("button", "panel-btn ghost sm", "Restore");
      restore.type = "button";
      restore.setAttribute("aria-label", `Restore ${item.title || item.url}`);
      restore.addEventListener("click", () => {
        sendFn("archived_tab_restore", { id: item.id });
        closeAllFn();
      });
      row.append(main, restore);
      list.appendChild(row);
    }
  }

  function renderArchivedTabs() {
    modal.appendChild(headerRow("Archived tabs"));
    const search = el("input", "panel-input");
    search.placeholder = "Search archived tabs...";
    search.value = state.archivedQuery;
    search.setAttribute("aria-label", "Search archived tabs");
    search.addEventListener("input", () => {
      state.archivedQuery = search.value;
      sendFn("archived_tabs_query", { query: search.value });
    });
    const wrap = el("div", "panel-body-col");
    wrap.appendChild(search);
    const list = el("div", "panel-scroll");
    list.id = "archived-rows";
    renderArchivedRows(list);
    wrap.appendChild(list);
    modal.appendChild(wrap);
    setTimeout(() => search.focus(), 0);
  }

  function renderBookmarksNavAndRows(nav, list) {
    if (nav) {
      nav.replaceChildren();
      const allBtn = el("button", `panel-nav-item${selectedFolderId === null ? " active" : ""}`, "All Bookmarks");
      allBtn.type = "button";
      allBtn.addEventListener("click", () => {
        selectedFolderId = null;
        sendFn("bookmarks_query", { folder_id: null, query: state.bookmarksQuery });
      });
      nav.appendChild(allBtn);

      for (const f of state.bookmarksData.folders) {
        const fb = el("button", `panel-nav-item${selectedFolderId === f.id ? " active" : ""}`, `${f.name} (${f.count})`);
        fb.type = "button";
        fb.addEventListener("click", () => {
          selectedFolderId = f.id;
          sendFn("bookmarks_query", { folder_id: f.id, query: state.bookmarksQuery });
        });
        nav.appendChild(fb);
      }
    }
    if (!list) return;
    list.replaceChildren();
    const bkms = state.bookmarksData.bookmarks;
    if (bkms.length === 0) {
      list.appendChild(el("div", "panel-empty", "No bookmarks in this folder"));
    } else {
      for (const b of bkms) {
        const row = el("div", "panel-list-row");
        const main = el("button", "panel-list-main", null);
        main.type = "button";
        main.append(
          el("span", "panel-row-title", b.title),
          el("span", "panel-row-sub", b.url),
        );
        main.addEventListener("click", () => {
          sendFn("navigate", { input: b.url });
          closeAllFn();
        });
        const editBtn = el("button", "icon-btn sm", null);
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
        const del = el("button", "icon-btn sm", null);
        del.type = "button";
        del.setAttribute("aria-label", `Delete ${b.title}`);
        del.appendChild(svgIcon(["M3 6h18", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6", "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"]));
        del.addEventListener("click", () => sendFn("bookmark_remove", { id: b.id, url: b.url }));
        row.append(main, editBtn, del);
        list.appendChild(row);
      }
    }
  }

  function renderBookmarks() {
    const impRow = el("div", "panel-inline-group");
    for (const src of ["chrome", "arc", "safari"]) {
      const b = el("button", "panel-btn ghost sm", `Import ${src[0].toUpperCase()}${src.slice(1)}`);
      b.type = "button";
      b.addEventListener("click", () => sendFn("bookmarks_import", { source: src }));
      impRow.appendChild(b);
    }
    modal.appendChild(headerRow("Bookmarks", impRow));

    const split = el("div", "panel-split");
    const nav = el("div", "panel-nav");
    nav.id = "bkm-folders-nav";

    const content = el("div", "panel-body-col");
    const search = el("input", "panel-input");
    search.placeholder = "Search bookmarks...";
    search.value = state.bookmarksQuery;
    search.setAttribute("aria-label", "Search bookmarks");
    search.addEventListener("input", () => {
      state.bookmarksQuery = search.value;
      sendFn("bookmarks_query", { folder_id: selectedFolderId, query: search.value });
    });
    content.appendChild(search);

    const list = el("div", "panel-scroll");
    list.id = "bookmarks-rows";
    renderBookmarksNavAndRows(nav, list);
    content.appendChild(list);
    split.append(nav, content);
    modal.appendChild(split);
  }

  function renderClearData() {
    modal.appendChild(headerRow("Clear browsing data"));
    const body = el("div", "panel-form");
    // PRD 13.2: range defaults to 7 days; history, cookies and cache on; saved passwords off.
    let chosenRange = "week";
    const seg = el("div", "panel-segmented");
    const ranges = [
      ["hour", "Last hour"],
      ["day", "24 hours"],
      ["week", "7 days"],
      ["all", "All time"],
    ];
    for (const [val, label] of ranges) {
      const btn = el("button", `panel-seg-btn${val === chosenRange ? " active" : ""}`, label);
      btn.type = "button";
      btn.addEventListener("click", () => {
        chosenRange = val;
        for (const s of seg.querySelectorAll(".panel-seg-btn")) s.classList.remove("active");
        btn.classList.add("active");
      });
      seg.appendChild(btn);
    }

    const mkSwitch = (text, checked, disabled) => {
      const row = el("label", "panel-switch-row");
      const inp = document.createElement("input");
      inp.type = "checkbox";
      inp.className = "panel-switch";
      inp.setAttribute("role", "switch");
      inp.checked = checked;
      inp.disabled = Boolean(disabled);
      row.append(el("span", null, text), inp);
      return { row, inp };
    };
    const cHist = mkSwitch("Browsing history", true);
    const cCookies = mkSwitch("Cookies and site data", true);
    const cCache = mkSwitch("Cached images and files", true);
    // Applies once the password manager exists (FR-SEC-07); until then it cannot be turned on.
    const cPasswords = mkSwitch("Saved passwords", false, true);

    const actions = el("div", "panel-actions");
    const cancel = el("button", "panel-btn ghost", "Cancel");
    cancel.type = "button";
    cancel.addEventListener("click", closeAllFn);
    const clear = el("button", "panel-btn primary", "Clear data");
    clear.type = "button";
    const switches = [cHist, cCookies, cCache];
    const syncClear = () => {
      clear.disabled = !switches.some((sw) => sw.inp.checked);
    };
    for (const sw of switches) sw.inp.addEventListener("change", syncClear);
    syncClear();
    clear.addEventListener("click", () => {
      if (clear.disabled) return;
      sendFn("clear_data", {
        range: chosenRange,
        history: cHist.inp.checked,
        cache: cCache.inp.checked,
        cookies: cCookies.inp.checked,
      });
      closeAllFn();
    });
    actions.append(cancel, clear);
    body.append(
      el("div", "panel-note", "Time range. This cannot be undone."),
      seg,
      cHist.row,
      cCookies.row,
      cCache.row,
      cPasswords.row,
      actions,
    );
    modal.appendChild(body);
  }

  // Confirm before closing several tabs (FR-TAB-17); Figma "Dialog / Close multiple tabs".
  function renderCloseTabs() {
    const info = state.closeTabs;
    if (!info) {
      closeAllFn();
      return;
    }
    modal.appendChild(headerRow(`Close ${info.count} tabs?`));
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

  function renderDownloads() {
    const clr = el("button", "panel-btn ghost sm", "Clear");
    clr.type = "button";
    clr.hidden = state.downloads.length === 0;
    clr.addEventListener("click", () => sendFn("downloads_clear", {}));
    modal.appendChild(headerRow("Downloads", clr));

    const list = el("div", "panel-scroll");
    if (state.downloads.length === 0) {
      list.appendChild(el("div", "panel-empty", "No downloads"));
    } else {
      for (const dl of state.downloads) {
        const row = el("div", "panel-dl-row");
        const top = el("div", "panel-dl-top");
        top.appendChild(el("span", "panel-row-title", dl.filename));
        const meta = dl.total_bytes
          ? `${formatBytes(dl.received_bytes)} / ${formatBytes(dl.total_bytes)}`
          : dl.state;
        top.appendChild(el("span", "panel-row-sub", meta));
        row.appendChild(top);

        if (dl.state === "active") {
          const track = el("div", "dl-progress-track");
          const bar = el("div", "dl-progress-bar");
          const pct = dl.total_bytes && dl.total_bytes > 0
            ? Math.min(100, Math.round((dl.received_bytes / dl.total_bytes) * 100))
            : 45;
          bar.style.width = `${pct}%`;
          track.appendChild(bar);
          row.appendChild(track);
        }
        if (dl.error) {
          row.appendChild(el("div", "panel-error-text", dl.error));
        }
        const btns = el("div", "panel-inline-group");
        if (dl.state === "completed") {
          const openBtn = el("button", "panel-btn ghost sm", "Open");
          openBtn.type = "button";
          openBtn.addEventListener("click", () => {
            sendFn("download_open", { id: dl.id, confirmed_executable: false });
          });
          const finderBtn = el("button", "panel-btn ghost sm", "Show in Finder");
          finderBtn.type = "button";
          finderBtn.addEventListener("click", () => sendFn("download_show_in_finder", { id: dl.id }));
          btns.append(openBtn, finderBtn);
        } else if (dl.state === "failed" || dl.state === "cancelled") {
          const retryBtn = el("button", "panel-btn ghost sm", "Retry");
          retryBtn.type = "button";
          retryBtn.addEventListener("click", () => sendFn("download_retry", { id: dl.id }));
          btns.appendChild(retryBtn);
        } else if (dl.state === "active") {
          const cancelBtn = el("button", "panel-btn ghost sm", "Cancel");
          cancelBtn.type = "button";
          cancelBtn.addEventListener("click", () => sendFn("download_cancel", { id: dl.id }));
          btns.appendChild(cancelBtn);
        }
        row.appendChild(btns);
        list.appendChild(row);
      }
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
    body.appendChild(el("div", "panel-row-sub", `Origin: ${info.origin || "local"} · Cookies: ${info.cookie_count}`));

    const zoomRow = el("div", "panel-list-row");
    zoomRow.appendChild(el("span", "panel-row-title", `Zoom (${info.zoom_pct}%)`));
    const zGrp = el("div", "panel-inline-group");
    const zOut = el("button", "panel-btn ghost sm", "−");
    zOut.type = "button";
    zOut.addEventListener("click", () => sendFn("site_zoom_step", { delta_pct: -10 }));
    const zReset = el("button", "panel-btn ghost sm", "100%");
    zReset.type = "button";
    zReset.disabled = info.zoom_pct === 100;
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
      prow.appendChild(el("span", "panel-row-title", p.permission[0].toUpperCase() + p.permission.slice(1)));
      const sel = el("select", "panel-input compact");
      for (const optVal of ["ask", "allow", "block"]) {
        const opt = el("option", null, optVal[0].toUpperCase() + optVal.slice(1));
        opt.value = optVal;
        opt.selected = p.decision === optVal;
        sel.appendChild(opt);
      }
      sel.addEventListener("change", () => {
        sendFn("site_permission_set", { origin: info.origin, permission: p.permission, decision: sel.value });
      });
      prow.appendChild(sel);
      body.appendChild(prow);
    }
    modal.appendChild(body);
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
    zr.disabled = zoom === 100;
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

  function renderPermissionPrompt() {
    const req = state.permissionPrompt;
    modal.appendChild(headerRow("Permission request"));
    if (!req) return;
    const body = el("div", "panel-form");
    body.appendChild(el("div", "panel-row-title", `${req.origin} wants to use your ${req.permission}`));
    const devSel = el("select", "panel-input");
    for (const d of req.devices || ["Default device"]) {
      const opt = el("option", null, d);
      opt.value = d;
      devSel.appendChild(opt);
    }
    const remWrap = el("label", "panel-check");
    const remChk = document.createElement("input");
    remChk.type = "checkbox";
    remChk.checked = true;
    remWrap.append(remChk, el("span", null, "Remember for this site"));
    const actions = el("div", "panel-actions");
    const dismiss = el("button", "panel-btn ghost", "Dismiss");
    dismiss.type = "button";
    dismiss.addEventListener("click", () => {
      sendFn("permission_prompt_respond", { request_id: req.request_id, decision: "ask", remember: false });
      closeAllFn();
    });
    const block = el("button", "panel-btn ghost", "Block");
    block.type = "button";
    block.addEventListener("click", () => {
      sendFn("permission_prompt_respond", { request_id: req.request_id, decision: "block", remember: remChk.checked });
      closeAllFn();
    });
    const allow = el("button", "panel-btn primary", "Allow");
    allow.type = "button";
    allow.addEventListener("click", () => {
      sendFn("permission_prompt_respond", { request_id: req.request_id, decision: "allow", remember: remChk.checked });
      closeAllFn();
    });
    actions.append(dismiss, block, allow);
    body.append(devSel, remWrap, actions);
    modal.appendChild(body);
    setTimeout(() => block.focus(), 0);
  }

  function renderSettings() {
    modal.appendChild(headerRow("Settings"));
    const st = state.settingsState;
    if (!st) {
      modal.appendChild(el("div", "panel-empty", "Loading settings..."));
      return;
    }
    const s = st.settings;
    const split = el("div", "panel-split");
    const nav = el("div", "panel-nav");
    const sections = [
      ["general", "General"],
      ["appearance", "Appearance"],
      ["privacy", "Privacy & Security"],
      ["search", "Search"],
      ["sidebar", "Sidebar & Tabs"],
      ["performance", "Performance"],
      ["shortcuts", "Shortcuts"],
      ["downloads", "Downloads"],
      ["profiles", "Profiles"],
      ["extensions", "Extensions (Soon)"],
      ["about", "About"],
    ];
    for (const [id, label] of sections) {
      const b = el("button", `panel-nav-item${settingsSection === id ? " active" : ""}`, label);
      b.type = "button";
      b.addEventListener("click", () => {
        settingsSection = id;
        if (id === "profiles") {
          state.profileForm = null;
          state.profileDelete = null;
          sendFn("profiles_query", {});
        }
        renderCurrentPanel();
      });
      nav.appendChild(b);
    }

    const col = el("div", "panel-scroll panel-form");
    const patch = (obj) => sendFn("settings_update", { patch: obj });
    if (st.read_only_schema) {
      col.appendChild(el("div", "panel-warn-box", `Read-only mode: file schema v${st.read_only_schema} is newer than app v1.`));
    }
    if (settingsSection === "general") {
      col.appendChild(el("div", "field-label", "Startup behavior"));
      const selStart = el("select", "panel-input");
      for (const [v, lbl] of [["restore", "Restore previous session"], ["newtab", "Open New Tab"], ["home", "Open Home page"]]) {
        const o = el("option", null, lbl);
        o.value = v;
        o.selected = s.general.startup === v;
        selStart.appendChild(o);
      }
      selStart.addEventListener("change", () => patch({ general: { startup: selStart.value } }));
      col.appendChild(selStart);

      col.appendChild(el("div", "field-label", "Home page"));
      const homeInp = el("input", "panel-input");
      homeInp.value = s.general.home_page;
      homeInp.addEventListener("change", () => patch({ general: { home_page: homeInp.value } }));
      col.appendChild(homeInp);

      const spWrap = el("label", "panel-check");
      const sp = document.createElement("input");
      sp.type = "checkbox";
      sp.checked = Boolean(s.general.spellcheck);
      sp.addEventListener("change", () => patch({ general: { spellcheck: sp.checked } }));
      spWrap.append(sp, el("span", null, "Enable spellcheck"));
      col.appendChild(spWrap);

      const act = el("div", "panel-inline-group");
      const defBtn = el("button", "panel-btn primary sm", st.is_default_browser ? "Default browser" : "Set as default browser");
      defBtn.type = "button";
      defBtn.addEventListener("click", () => sendFn("set_default_browser", {}));
      const onbBtn = el("button", "panel-btn ghost sm", "Reopen Welcome tour");
      onbBtn.type = "button";
      onbBtn.addEventListener("click", () => openPanel("onboarding"));
      act.append(defBtn, onbBtn);
      col.appendChild(act);
    } else if (settingsSection === "appearance") {
      col.appendChild(el("div", "panel-row-sub", "Lethe uses a fixed Dark mode palette (Lethe tokens) without light or accent overrides."));
      col.appendChild(el("div", "field-label", `Sidebar width (${s.appearance.sidebar_width} px)`));
      const densSel = el("select", "panel-input");
      for (const [v, l] of [["comfortable", "Comfortable"], ["compact", "Compact"]]) {
        const o = el("option", null, l);
        o.value = v;
        o.selected = s.appearance.density === v;
        densSel.appendChild(o);
      }
      densSel.addEventListener("change", () => patch({ appearance: { density: densSel.value } }));
      col.append(el("div", "field-label", "Density"), densSel);

      col.appendChild(el("div", "panel-group-label", "Address bar"));
      const addrCard = el("div", "setting-card");
      const posSel = el("select", "panel-input compact");
      for (const [v, l] of [["sidebar", "Sidebar"], ["top", "Top of page"]]) {
        const o = el("option", null, l);
        o.value = v;
        o.selected = (s.appearance.address_bar_position || "sidebar") === v;
        posSel.appendChild(o);
      }
      posSel.addEventListener("change", () => patch({ appearance: { address_bar_position: posSel.value } }));
      const fullUrl = document.createElement("input");
      fullUrl.type = "checkbox";
      fullUrl.className = "panel-switch";
      fullUrl.setAttribute("role", "switch");
      fullUrl.checked = s.appearance.show_full_url !== false;
      fullUrl.addEventListener("change", () => patch({ appearance: { show_full_url: fullUrl.checked } }));
      const addrRow = (title, hint, control) => {
        const row = el("div", "setting-row");
        const text = el("div", "setting-row-text");
        text.append(el("div", "setting-row-title", title), el("div", "setting-row-hint", hint));
        row.append(text, control);
        return row;
      };
      addrCard.append(
        addrRow("Position", "Keep the address bar in the sidebar or show it above the page.", posSel),
        addrRow("Show full URL", "Show the whole address. Off shows only the site name until you click it.", fullUrl),
      );
      col.appendChild(addrCard);
    } else if (settingsSection === "privacy") {
      const blkChk = el("label", "panel-check");
      const blkI = document.createElement("input");
      blkI.type = "checkbox";
      blkI.checked = Boolean(s.privacy.content_blocking);
      blkI.addEventListener("change", () => patch({ privacy: { content_blocking: blkI.checked } }));
      blkChk.append(blkI, el("span", null, "Block third-party trackers & ads"));
      col.appendChild(blkChk);

      const hChk = el("label", "panel-check");
      const hI = document.createElement("input");
      hI.type = "checkbox";
      hI.checked = Boolean(s.privacy.https_first);
      hI.addEventListener("change", () => patch({ privacy: { https_first: hI.checked } }));
      hChk.append(hI, el("span", null, "HTTPS-First mode (upgrade HTTP automatically)"));
      col.appendChild(hChk);

      col.appendChild(el("div", "panel-row-sub", "Saved passwords: macOS Keychain (Soon)"));
      const clrB = el("button", "panel-btn danger sm", "Clear browsing data...");
      clrB.type = "button";
      clrB.addEventListener("click", () => openPanel("clear_data"));
      col.appendChild(clrB);
    } else if (settingsSection === "search") {
      for (const eng of st.search_engines) {
        const lbl = el("label", "panel-check");
        const r = document.createElement("input");
        r.type = "radio";
        r.name = "lethe-engine";
        r.checked = eng.is_default;
        r.addEventListener("change", () => sendFn("search_engine_set_default", { keyword: eng.keyword }));
        lbl.append(r, el("span", null, `${eng.name} (${eng.url_template})`));
        col.appendChild(lbl);
      }
      col.appendChild(el("div", "panel-group-label", "Add custom engine"));
      const nIn = el("input", "panel-input");
      nIn.placeholder = "Engine name";
      const uIn = el("input", "panel-input");
      uIn.placeholder = "https://example.com/search?q={searchTerms}";
      const addB = el("button", "panel-btn primary sm", "Add engine");
      addB.type = "button";
      addB.addEventListener("click", () => {
        sendFn("search_engine_add", { name: nIn.value, url_template: uIn.value });
        nIn.value = "";
        uIn.value = "";
      });
      col.append(nIn, uIn, addB);
    } else if (settingsSection === "sidebar") {
      const selHide = el("select", "panel-input");
      for (const [v, l] of [["never", "Never auto-hide"], ["on_hover", "Collapse & peek on hover"], ["always", "Always collapsed"]]) {
        const o = el("option", null, l);
        o.value = v;
        o.selected = s.sidebar.auto_hide === v;
        selHide.appendChild(o);
      }
      selHide.addEventListener("change", () => patch({ sidebar: { auto_hide: selHide.value } }));
      col.appendChild(el("div", "field-label", "Sidebar auto-hide"), selHide);
      const confirmLbl = el("label", "panel-check");
      const confirmBox = document.createElement("input");
      confirmBox.type = "checkbox";
      confirmBox.checked = s.sidebar.confirm_close_many_tabs !== false;
      confirmBox.addEventListener("change", () => patch({ sidebar: { confirm_close_many_tabs: confirmBox.checked } }));
      confirmLbl.append(confirmBox, el("span", null, "Ask before closing several tabs at once"));
      col.appendChild(confirmLbl);
    } else if (settingsSection === "performance") {
      // Figma "Settings / Performance" (83:3696): two cards, each row a title, a hint and one control.
      const perf = s.performance || {};
      const mkRow = (title, hint, control) => {
        const row = el("div", "setting-row");
        const text = el("div", "setting-row-text");
        text.append(el("div", "setting-row-title", title), el("div", "setting-row-hint", hint));
        row.append(text, control);
        return row;
      };
      const mkSwitch = (checked, onChange, disabled) => {
        const inp = document.createElement("input");
        inp.type = "checkbox";
        inp.className = "panel-switch";
        inp.setAttribute("role", "switch");
        inp.checked = Boolean(checked);
        inp.disabled = Boolean(disabled);
        inp.addEventListener("change", () => onChange(inp.checked));
        return inp;
      };
      col.appendChild(el("div", "settings-lead", "Keep many tabs open and stay light."));

      col.appendChild(el("div", "panel-group-label", "Memory saver"));
      const memCard = el("div", "setting-card");
      memCard.appendChild(mkRow(
        "Sleep inactive tabs",
        "Free memory from tabs you are not using. They reload when opened.",
        mkSwitch(perf.sleep_enabled, (v) => patch({ performance: { sleep_enabled: v } })),
      ));

      const delaySel = el("select", "panel-input compact");
      const minutes = [5, 15, 30, 60, 120, 240];
      const cur = Number(perf.sleep_after_minutes) || 30;
      if (!minutes.includes(cur)) minutes.push(cur);
      minutes.sort((x, y) => x - y);
      for (const m of minutes) {
        const label = m < 60 ? `${m} minutes` : m % 60 === 0 ? `${m / 60} hour${m === 60 ? "" : "s"}` : `${m} minutes`;
        const o = el("option", null, label);
        o.value = String(m);
        o.selected = m === cur;
        delaySel.appendChild(o);
      }
      delaySel.disabled = !perf.sleep_enabled;
      delaySel.addEventListener("change", () => patch({ performance: { sleep_after_minutes: Number(delaySel.value) } }));
      memCard.appendChild(mkRow("Put tabs to sleep after", "Time without activity.", delaySel));

      const manageBtn = el("button", "panel-btn ghost sm", "Manage");
      manageBtn.type = "button";
      const editor = el("div", "setting-editor");
      editor.hidden = true;
      const ta = el("textarea", "panel-input");
      ta.rows = 5;
      ta.placeholder = "One site per line, e.g. music.example.com";
      ta.value = (perf.never_sleep || []).join("\n");
      const saveBtn = el("button", "panel-btn primary sm", "Save");
      saveBtn.type = "button";
      saveBtn.addEventListener("click", () => {
        const list = ta.value.split(/[\n,]+/).map((x) => x.trim()).filter(Boolean);
        patch({ performance: { never_sleep: list } });
        editor.hidden = true;
      });
      editor.append(ta, el("div", "setting-row-hint", "A site also covers its subdomains. Invalid entries are dropped."), saveBtn);
      manageBtn.addEventListener("click", () => {
        editor.hidden = !editor.hidden;
      });
      memCard.appendChild(mkRow("Never sleep these sites", "Dev servers, music, calls and other long-running pages.", manageBtn));
      memCard.appendChild(editor);
      col.appendChild(memCard);

      col.appendChild(el("div", "panel-group-label", "For developers"));
      const devCard = el("div", "setting-card");
      devCard.appendChild(mkRow(
        "Keep localhost tabs awake",
        "Local dev servers and hot reload stay connected.",
        mkSwitch(perf.keep_localhost_awake, (v) => patch({ performance: { keep_localhost_awake: v } })),
      ));
      devCard.appendChild(mkRow(
        "Show memory usage on tab hover (Soon)",
        "See which tabs are heavy. Needs per-tab memory, which is not built yet.",
        mkSwitch(false, () => {}, true),
      ));
      const tmBtn = el("button", "panel-btn ghost sm", "Open");
      tmBtn.type = "button";
      tmBtn.disabled = true;
      devCard.appendChild(mkRow("Task manager (Soon)", "Memory and CPU per tab. Shortcut ⇧Esc.", tmBtn));
      col.appendChild(devCard);
    } else if (settingsSection === "shortcuts") {
      const list = [
        ["New Tab", "⌘T"],
        ["New Private Window", "⌘⇧N"],
        ["Command Palette", "⌘K"],
        ["Toggle Sidebar", "⌘S"],
        ["Save Page As...", "⌘⇧S"],
        ["Tab Overview", "⌘⇧A"],
        ["Toggle Split View", "⌥⌘S"],
        ["Picture-in-Picture", "⌥⌘P"],
        ["History", "⌘Y"],
        ["Bookmarks", "⌥⌘B"],
        ["Add Bookmark", "⌘D"],
        ["Downloads", "⌘⇧J"],
        ["Switch Tab 1..9", "⌘1..9"],
        ["Previous / Next Tab", "⌘⇧[ / ⌘⇧]"],
        ["Settings", "⌘,"],
      ];
      for (const [act, key] of list) {
        const r = el("div", "panel-list-row");
        r.append(el("span", "panel-row-title", act), el("span", "palette-shortcut", key));
        col.appendChild(r);
      }
    } else if (settingsSection === "downloads") {
      const folderRow = el("div", "panel-list-row");
      const folderText = el("div", "panel-list-main", null);
      folderText.append(
        el("span", "panel-row-title", "Download folder"),
        el("span", "panel-row-sub", s.downloads.directory),
      );
      const choose = el("button", "panel-btn ghost sm", "Choose...");
      choose.type = "button";
      choose.setAttribute("aria-label", "Choose download folder");
      choose.addEventListener("click", () => sendFn("downloads_choose_folder", {}));
      folderRow.append(folderText, choose);
      col.appendChild(folderRow);
      const dlToggle = (key, label) => {
        const chk = el("label", "panel-check");
        const input = document.createElement("input");
        input.type = "checkbox";
        input.checked = Boolean(s.downloads[key]);
        input.addEventListener("change", () => patch({ downloads: { [key]: input.checked } }));
        chk.append(input, el("span", null, label));
        col.appendChild(chk);
      };
      dlToggle("ask_each_time", "Ask where to save each file");
      dlToggle("notify_on_complete", "Show a notification when a download finishes");
      dlToggle("warn_executables", "Warn before opening executable files");
      dlToggle("cleanup_list", "Remove finished downloads from the list after 30 days");
      col.appendChild(el("div", "panel-row-sub", "Cleanup only clears the list. Downloaded files stay where they are."));
    } else if (settingsSection === "profiles") {
      renderProfilesSection(col);
    } else if (settingsSection === "about") {
      const icon = el("img");
      icon.src = "lethe://chrome/lethe-app-icon.svg";
      icon.width = 96;
      icon.height = 96;
      icon.alt = "";
      col.append(icon, el("div", "panel-row-title", `Lethe Browser v${st.app_version}`));
      col.appendChild(el("div", "panel-row-sub", "Quiet macOS browser built on WKWebView. Zero telemetry."));
      col.appendChild(el("div", "panel-group-label", "Architecture"));
      col.appendChild(el("div", "panel-row-sub", "Rust · Wry · WebKit (WKWebView) · HTML/CSS interface"));
      const upChk = el("label", "panel-check");
      const upI = document.createElement("input");
      upI.type = "checkbox";
      upI.checked = Boolean(s.updates.check_enabled);
      upI.addEventListener("change", () => patch({ updates: { check_enabled: upI.checked } }));
      upChk.append(upI, el("span", null, "Opt-in manual update checks"));
      const chkBtn = el("button", "panel-btn primary sm", "Check for update");
      chkBtn.type = "button";
      chkBtn.addEventListener("click", () => sendFn("check_for_updates", {}));
      col.append(upChk, chkBtn);
    } else {
      col.appendChild(el("div", "panel-empty", "Coming in a future milestone."));
    }

    split.append(nav, col);
    modal.appendChild(split);
  }

  function renderOnboarding() {
    modal.appendChild(headerRow(`Welcome to Lethe (${state.onboardingStep} of 3)`));
    const body = el("div", "panel-form");
    if (state.onboardingStep === 1) {
      body.append(
        el("div", "panel-row-title", "Browser, quietly."),
        el("div", "panel-row-sub", "Fast, private macOS browsing with calm focus and native WebKit speed."),
      );
    } else if (state.onboardingStep === 2) {
      body.appendChild(el("div", "panel-row-title", "Import bookmarks (optional)"));
      const g = el("div", "panel-inline-group");
      for (const src of ["chrome", "arc", "safari"]) {
        const b = el("button", "panel-btn ghost sm", `Import ${src[0].toUpperCase()}${src.slice(1)}`);
        b.type = "button";
        b.addEventListener("click", () => sendFn("bookmarks_import", { source: src }));
        g.appendChild(b);
      }
      body.appendChild(g);
    } else {
      body.appendChild(el("div", "panel-row-title", "Search engine & Default browser"));
      const def = el("button", "panel-btn primary sm", "Set Lethe as default browser");
      def.type = "button";
      def.addEventListener("click", () => sendFn("set_default_browser", {}));
      body.appendChild(def);
    }
    const actions = el("div", "panel-actions");
    const skip = el("button", "panel-btn ghost", "Skip");
    skip.type = "button";
    skip.addEventListener("click", () => {
      sendFn("onboarding_finish", {});
      closeAllFn();
    });
    const next = el("button", "panel-btn primary", state.onboardingStep < 3 ? "Continue" : "Finish");
    next.type = "button";
    next.addEventListener("click", () => {
      if (state.onboardingStep < 3) {
        state.onboardingStep += 1;
        renderCurrentPanel();
      } else {
        sendFn("onboarding_finish", {});
        closeAllFn();
      }
    });
    actions.append(skip, next);
    body.appendChild(actions);
    modal.appendChild(body);
  }

  function renderViewSource() {
    const sv = state.sourceViewer || { url: "", source: "" };
    modal.appendChild(headerRow(`Source: ${sv.url}`));
    const pre = el("pre", "source-pre", sv.source);
    modal.appendChild(pre);
  }

  function renderCurrentPanel() {
    if (!currentPanel) return;
    modal.replaceChildren();
    if (currentPanel === "add_bookmark") renderAddBookmark();
    else if (currentPanel === "history") renderHistory();
    else if (currentPanel === "archived_tabs") renderArchivedTabs();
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
    else if (currentPanel === "view_source") renderViewSource();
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
      } else if (btn.id === "btn-split-narrow") {
        sendFn("split_ratio_set", { ratio_pct: Math.max(25, (state.splitState.ratio_pct || 50) - 10) });
      } else if (btn.id === "btn-split-even") {
        sendFn("split_ratio_set", { ratio_pct: 50 });
      } else if (btn.id === "btn-split-wide") {
        sendFn("split_ratio_set", { ratio_pct: Math.min(75, (state.splitState.ratio_pct || 50) + 10) });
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
      if (ev.type === "history_list") {
        state.history = ev.entries || [];
        if (currentPanel === "history") {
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
        if (currentPanel === "bookmarks") {
          const nav = document.getElementById("bkm-folders-nav");
          const rows = document.getElementById("bookmarks-rows");
          if (nav && rows) renderBookmarksNavAndRows(nav, rows);
          else renderCurrentPanel();
        }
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
      if (ev.type === "settings_state") {
        state.settingsState = ev;
        if (ev.settings && ev.settings.appearance && ev.settings.appearance.density) {
          document.body.dataset.density = ev.settings.appearance.density;
        }
        if (currentPanel === "settings") renderCurrentPanel();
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
      if (ev.type === "toast") {
        showToast(ev.level, ev.message, ev.detail);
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
      if (ev.type === "hover_url") {
        if (hoverPill) {
          if (ev.url) {
            hoverPill.textContent = ev.url;
            hoverPill.hidden = false;
          } else {
            hoverPill.hidden = true;
          }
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
