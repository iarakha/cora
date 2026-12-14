(() => {
  // The same chrome document runs twice per window: in the sidebar view and, when the address bar
  // sits above the page (FR-NAV-09), in the toolbar view (`?region=toolbar`).
  const REGION = new URLSearchParams(window.location.search).get("region") === "toolbar" ? "toolbar" : "sidebar";
  document.body.dataset.region = REGION;
  const TOOLBAR_EVENTS = new Set([
    "tabs_changed",
    "nav_state",
    "focus_address_bar",
    "autocomplete_suggestion",
    "sidebar_state",
    "address_bar_position",
    "settings_state",
    "window_fullscreen",
    "window_focus",
    "bookmark_status",
    "private_mode",
    "internal_page",
  ]);
  let showFullUrl = true;
  let nextSeq = 1;
  let activeTabUrl = "";
  let activeTabId = null;
  let activeLoading = false;
  // The Lethe page covering the tab (History and the like) and the tab's own state under it.
  let internalAddress = null;
  let activeNav = { security: "neutral", canBack: false, canForward: false };

  const sidebar = document.getElementById("sidebar");
  const addressForm = document.getElementById("address-form");
  const addressInput = document.getElementById("address-input");
  const securityIcon = document.getElementById("security-icon");
  const findBar = document.getElementById("find-bar");
  const findInput = document.getElementById("find-input");
  const findCount = document.getElementById("find-count");
  const btnFindPrev = document.getElementById("btn-find-prev");
  const btnFindNext = document.getElementById("btn-find-next");
  const btnFindCase = document.getElementById("btn-find-case");
  const btnFindClose = document.getElementById("btn-find-close");
  const btnBack = document.getElementById("btn-back");
  const btnForward = document.getElementById("btn-forward");
  const btnReload = document.getElementById("btn-reload");
  const btnDownloads = document.getElementById("btn-downloads");
  const btnPageActions = document.getElementById("btn-page-actions");
  const btnBookmark = document.getElementById("btn-bookmark");
  const btnHistory = document.getElementById("btn-history");
  const btnShare = document.getElementById("btn-share");
  const btnSettings = document.getElementById("btn-settings");
  let activeTabTitle = "";
  let findCaseSensitive = false;
  const btnSidebarToggle = document.getElementById("btn-sidebar-toggle");
  const btnNewTab = document.getElementById("btn-new-tab");
  const peekTopStrip = document.getElementById("peek-top-strip");
  const peekBackdrop = document.getElementById("peek-backdrop");
  const pinnedSection = document.getElementById("pinned-section");
  const pinnedGrid = document.getElementById("pinned-grid");
  const pinnedDropHint = document.getElementById("pinned-drop-hint");
  const tabList = document.getElementById("tab-list");
  const contextMenu = document.getElementById("tab-context-menu");
  const paletteOverlay = document.getElementById("palette-overlay");
  const paletteInput = document.getElementById("palette-input");
  const paletteResults = document.getElementById("palette-results");
  const overviewOverlay = document.getElementById("overview-overlay");
  const overviewSearch = document.getElementById("overview-search");
  const overviewGrid = document.getElementById("overview-grid");
  const btnOverviewClose = document.getElementById("btn-overview-close");

  let latestTabs = [];
  let dragState = null;
  let sidebarCollapsed = false;
  let sidebarPeeking = false;
  let paletteItems = [];
  let paletteSelected = 0;
  let lastAutocompleteFull = null;

  function send(cmd, args) {
    const payload = { v: 1, id: nextSeq++, cmd };
    if (args !== undefined) {
      payload.args = args;
    }
    window.ipc.postMessage(JSON.stringify(payload));
  }

  function makeGlobeSvg() {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("class", "tab-globe");
    svg.setAttribute("aria-hidden", "true");
    for (const d of [
      "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z",
      "M2 12h20",
      "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20Z",
    ]) {
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    return svg;
  }

  function makeAudioSvg(muted) {
    const ns = "http://www.w3.org/2000/svg";
    const span = document.createElement("span");
    span.className = "tab-audio";
    span.title = muted ? "Muted" : "Playing audio";
    span.setAttribute("aria-label", muted ? "Muted" : "Playing audio");
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const paths = muted
      ? ["M11 5 6 9H2v6h4l5 4V5Z", "m22 9-6 6", "m16 9 6 6"]
      : [
          "M11 5 6 9H2v6h4l5 4V5Z",
          "M15.54 8.46a5 5 0 0 1 0 7.07",
          "M19.07 4.93a10 10 0 0 1 0 14.14",
        ];
    for (const d of paths) {
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    span.appendChild(svg);
    return span;
  }

  function makeTabIcon(tab) {
    const iconSlot = document.createElement("span");
    iconSlot.className = "tab-icon-slot";
    // A tab without an icon of its own borrows the one of another open tab on the same site.
    const favicon = tab.favicon || window.LetheTree.iconFor(tab.url);
    const letter = tab.discarded ? siteLetter(tab) : "";
    const fallback = () => {
      if (!letter) return makeGlobeSvg();
      const tile = document.createElement("span");
      tile.className = "tab-letter";
      tile.setAttribute("aria-hidden", "true");
      tile.textContent = letter;
      return tile;
    };
    if (tab.loading) {
      const spin = document.createElement("span");
      spin.className = "tab-spinner";
      iconSlot.appendChild(spin);
    } else if (favicon) {
      const img = document.createElement("img");
      img.className = "tab-favicon";
      img.alt = "";
      img.src = favicon;
      img.addEventListener("error", () => {
        iconSlot.replaceChildren(fallback());
      });
      iconSlot.appendChild(img);
    } else {
      iconSlot.appendChild(fallback());
    }
    return iconSlot;
  }

  /** First letter of a web page's site name; empty for other pages, which keep the globe. */
  function siteLetter(tab) {
    if (!/^https?:/i.test(tab.url || "")) return "";
    try {
      return new URL(tab.url).hostname.replace(/^www\./, "").charAt(0).toUpperCase();
    } catch {
      return "";
    }
  }

  /** A tab whose page is unloaded gets a dimmed icon; the words beside it say so too. */
  function markAsleep(li, tab, active) {
    const asleep = Boolean(tab.discarded) && tab.id !== active;
    li.classList.toggle("asleep", asleep);
    return asleep;
  }

  /** The line above the tab list, there when pins or bookmarks sit above it. */
  function syncDivider() {
    document.getElementById("section-divider").hidden =
      pinnedSection.hidden && document.getElementById("bm-section").hidden;
  }

  function clearDragVisuals() {
    sidebar.classList.remove("dragging-tab");
    pinnedSection.classList.remove("drop-over");
    pinnedDropHint.hidden = true;
    for (const el of sidebar.querySelectorAll(".drag-over")) {
      el.classList.remove("drag-over");
    }
  }

  function startDrag(ev, tab) {
    closeContextMenu();
    dragState = { tabId: tab.id, fromPinned: Boolean(tab.pinned) };
    sidebar.classList.add("dragging-tab");
    if (pinnedGrid.children.length === 0) {
      pinnedDropHint.hidden = false;
    }
    if (ev.dataTransfer) {
      ev.dataTransfer.effectAllowed = "move";
      ev.dataTransfer.setData("text/plain", String(tab.id));
    }
  }

  function closeContextMenu() {
    if (!contextMenu.hidden) {
      contextMenu.hidden = true;
      contextMenu.replaceChildren();
      releaseMenuRoom();
    }
  }

  function copyTabUrl(url) {
    if (url) {
      send("copy_text", { text: url });
    }
  }

  function openContextMenu(tab, clientX, clientY, sectionIdx, sectionLen) {
    const hasOthers = sectionLen > 1;
    const hasBelow = sectionIdx + 1 < sectionLen;
    const items = [
      {
        label: tab.pinned ? "Unpin" : "Pin",
        onClick: () => send("tab_pin", { tab: tab.id, pinned: !tab.pinned }),
      },
      {
        label: "Duplicate",
        onClick: () => send("tab_duplicate", { tab: tab.id }),
      },
      {
        label: tab.muted ? "Unmute" : "Mute",
        onClick: () => send("tab_mute_toggle", { tab: tab.id }),
      },
      {
        label: "Copy link",
        onClick: () => copyTabUrl(tab.url),
      },
      {
        label: "Move to new window",
        onClick: () => send("tab_move_to_new_window", { tab: tab.id }),
      },
      { separator: true },
      {
        label: "Close",
        onClick: () => send("tab_close", { tab: tab.id }),
      },
    ];

    if (tab.pinned) {
      // "Close" only unloads a pinned page; these are the ways to take the pin away.
      items.push({
        label: "Close and unpin",
        onClick: () => {
          send("tab_pin", { tab: tab.id, pinned: false });
          send("tab_close", { tab: tab.id });
        },
      });
    } else {
      items.push(
        {
          label: "Close others",
          disabled: !hasOthers,
          onClick: () => send("tab_close_others", { keep: tab.id }),
        },
        {
          label: "Close below",
          disabled: !hasBelow,
          onClick: () => send("tab_close_below", { tab: tab.id }),
        },
      );
    }

    showMenu(items, clientX, clientY);
  }

  function showMenu(items, clientX, clientY) {
    closeContextMenu();
    for (const item of items) {
      const li = document.createElement("li");
      if (item.separator) {
        li.className = "context-menu-sep";
        li.setAttribute("role", "separator");
        contextMenu.appendChild(li);
        continue;
      }
      li.className = "context-menu-item";
      li.setAttribute("role", "none");
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "context-menu-btn";
      btn.setAttribute("role", "menuitem");
      btn.disabled = Boolean(item.disabled);
      btn.textContent = item.label;
      btn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        if (btn.disabled) {
          return;
        }
        closeContextMenu();
        item.onClick();
      });
      li.appendChild(btn);
      contextMenu.appendChild(li);
    }

    contextMenu.hidden = false;
    needMenuRoom();
    const sbRect = sidebar.getBoundingClientRect();
    const menuRect = contextMenu.getBoundingClientRect();
    // Icons: the menu opens beside the 84-point sidebar, over the page (the view grows to the window for it).
    const roomW = sidebarIcons() ? Math.max(sbRect.width, clientX + menuRect.width + 16) : sbRect.width;
    const x = Math.max(8, Math.min(clientX, roomW - menuRect.width - 8));
    const y = Math.max(8, Math.min(clientY, sbRect.height - menuRect.height - 8));
    contextMenu.style.left = `${x}px`;
    contextMenu.style.top = `${y}px`;
    const firstBtn = contextMenu.querySelector(".context-menu-btn:not(:disabled)");
    if (firstBtn) {
      firstBtn.focus();
    }
  }

  function renderTabs(tabs, active) {
    latestTabs = tabs;
    activeTabId = active;
    closeContextMenu();
    pinnedGrid.replaceChildren();
    tabList.replaceChildren();

    const pinnedTabs = tabs.filter((t) => Boolean(t.pinned));
    const normalTabs = tabs.filter((t) => !t.pinned);
    pinnedSection.hidden = pinnedTabs.length === 0;
    syncDivider();
    pinnedDropHint.hidden = !(dragState && pinnedTabs.length === 0);

    pinnedTabs.forEach((tab, pinIndex) => {
      const li = document.createElement("li");
      li.className = "pinned-tile";
      if (tab.id === active) {
        li.classList.add("active");
        activeTabUrl = tab.url;
        activeLoading = Boolean(tab.loading);
        renderAddressBar();
      }
      if (tab.loading) {
        li.classList.add("loading");
      }
      if (tab.unread) {
        li.classList.add("unread");
      }
      li.draggable = true;
      li.dataset.tabId = String(tab.id);
      li.dataset.pinIndex = String(pinIndex);
      li.setAttribute("role", "tab");
      li.setAttribute("aria-selected", String(tab.id === active));
      const pinBase = tab.title || tab.url || "Tab";
      const pinAudio = tab.muted ? ", Muted" : tab.audio_playing ? ", Playing audio" : "";
      const asleep = markAsleep(li, tab, active);
      li.setAttribute("aria-label", `${pinBase}, pinned tab${pinAudio}${asleep ? ", asleep" : ""}`);
      li.title = `${tab.title || tab.url}${asleep ? "\nSleeping · Click to wake" : ""}`;
      li.appendChild(makeTabIcon(tab));
      if (tab.muted || tab.audio_playing) {
        li.appendChild(makeAudioSvg(Boolean(tab.muted)));
      }

      li.addEventListener("click", () => send("tab_activate", { tab: tab.id }));
      li.addEventListener("contextmenu", (ev) => {
        ev.preventDefault();
        openContextMenu(tab, ev.clientX, ev.clientY, pinIndex, pinnedTabs.length);
      });
      li.addEventListener("dragstart", (ev) => startDrag(ev, tab));
      li.addEventListener("dragover", (ev) => {
        if (!dragState) {
          return;
        }
        ev.preventDefault();
        ev.stopPropagation();
        li.classList.add("drag-over");
      });
      li.addEventListener("dragleave", () => li.classList.remove("drag-over"));
      li.addEventListener("drop", (ev) => {
        if (!dragState) {
          return;
        }
        ev.preventDefault();
        ev.stopPropagation();
        const dragged = dragState.tabId;
        dragState = null;
        clearDragVisuals();
        if (dragged !== tab.id) {
          send("tab_move", { tab: dragged, pinned: true, index: pinIndex });
        }
      });
      li.addEventListener("dragend", () => {
        dragState = null;
        clearDragVisuals();
      });

      pinnedGrid.appendChild(li);
    });

    if (normalTabs.length === 0) {
      const empty = document.createElement("li");
      empty.className = "tab-empty";
      empty.textContent = "All tabs are pinned";
      tabList.appendChild(empty);
      return;
    }

    normalTabs.forEach((tab, normalIndex) => {
      const li = document.createElement("li");
      li.className = "tab-item";
      li.addEventListener("mouseenter", () => send("tab_memory_query", { tab: tab.id }));
      if (tab.id === active) {
        li.classList.add("active");
        activeTabUrl = tab.url;
        activeLoading = Boolean(tab.loading);
        renderAddressBar();
      }
      if (tab.loading) {
        li.classList.add("loading");
      }
      li.draggable = true;
      li.dataset.tabId = String(tab.id);
      li.dataset.normalIndex = String(normalIndex);
      li.setAttribute("role", "tab");
      li.setAttribute("aria-selected", String(tab.id === active));
      li.addEventListener("click", () => send("tab_activate", { tab: tab.id }));
      li.addEventListener("contextmenu", (ev) => {
        ev.preventDefault();
        openContextMenu(tab, ev.clientX, ev.clientY, normalIndex, normalTabs.length);
      });
      li.addEventListener("dragstart", (ev) => startDrag(ev, tab));
      li.addEventListener("dragover", (ev) => {
        if (!dragState) {
          return;
        }
        ev.preventDefault();
        ev.stopPropagation();
        li.classList.add("drag-over");
      });
      li.addEventListener("dragleave", () => li.classList.remove("drag-over"));
      li.addEventListener("drop", (ev) => {
        if (!dragState) {
          return;
        }
        ev.preventDefault();
        ev.stopPropagation();
        const dragged = dragState.tabId;
        dragState = null;
        clearDragVisuals();
        if (dragged !== tab.id) {
          send("tab_move", { tab: dragged, pinned: false, index: normalIndex });
        }
      });
      li.addEventListener("dragend", () => {
        dragState = null;
        clearDragVisuals();
      });

      li.appendChild(makeTabIcon(tab));

    const titleText = tab.title || tab.url || "New Tab";
      if (tab.id === active) {
        activeTabTitle = titleText;
      }
      const title = document.createElement("span");
      title.className = "tab-title";
      title.textContent = titleText;
      const asleep = markAsleep(li, tab, active);
      if (asleep) {
        li.setAttribute("aria-label", `${titleText}, asleep`);
      }
      const sleeping = asleep ? "\nSleeping · Click to wake" : "";
      title.title = `${titleText}${sleeping}`;
      // The icon sidebar hides the name, so the tooltip leads with it (U-20).
      li.title = `${titleText}\n${tab.url}${sleeping}`;
      li.appendChild(title);

      if (tab.muted || tab.audio_playing) {
        li.appendChild(makeAudioSvg(Boolean(tab.muted)));
      }

      const close = document.createElement("button");
      close.className = "tab-close";
      close.type = "button";
      close.setAttribute("aria-label", `Close tab ${tab.title || tab.url || ""}`.trim());
      close.textContent = "×";
      close.addEventListener("click", (ev) => {
        ev.stopPropagation();
        send("tab_close", { tab: tab.id });
      });
      li.appendChild(close);

      tabList.appendChild(li);
    });
  }

  function setReloadMode(loading) {
    activeLoading = loading;
    btnReload.title = loading ? "Stop loading" : "Reload (Cmd+R)";
    btnReload.setAttribute("aria-label", loading ? "Stop loading" : "Reload");
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const paths = loading
      ? ["M18 6 6 18", "M6 6l12 12"]
      : ["M3 12a9 9 0 0 1 15-6.7L21 8", "M21 3v5h-5", "M21 12a9 9 0 0 1-15 6.7L3 16", "M8 16H3v5"];
    for (const d of paths) {
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    btnReload.replaceChildren(svg);
  }

  function setSecurityIcon(state) {
    if (state === "lethe") {
      securityIcon.className = "security-icon security-btn";
      securityIcon.setAttribute("aria-label", "Lethe page");
      securityIcon.title = "";
      const img = document.createElement("img");
      img.src = "lethe://ui/lethe-icon-transparent.svg";
      img.alt = "";
      securityIcon.replaceChildren(img);
      return;
    }
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    securityIcon.className = "security-icon security-btn";
    let paths;
    if (state === "secure") {
      securityIcon.classList.add("secure");
      securityIcon.setAttribute("aria-label", "Secure connection");
      securityIcon.title = "Secure connection (HTTPS)";
      paths = [
        "M7 11V7a5 5 0 0 1 10 0v4",
        "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2Z",
      ];
    } else if (state === "warning") {
      securityIcon.classList.add("warning");
      securityIcon.setAttribute("aria-label", "Connection is not secure");
      securityIcon.title = "Connection is not secure";
      paths = [
        "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z",
        "M12 9v4",
        "M12 17h.01",
      ];
    } else if (state === "search") {
      securityIcon.setAttribute("aria-label", "Search");
      securityIcon.title = "";
      paths = ["M11 3a8 8 0 1 0 0 16 8 8 0 0 0 0-16Z", "m21 21-4.3-4.3"];
    } else {
      securityIcon.setAttribute("aria-label", "Page");
      securityIcon.title = "";
      paths = [
        "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z",
        "M2 12h20",
        "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20Z",
      ];
    }
    for (const d of paths) {
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    securityIcon.replaceChildren(svg);
  }

  function isNewTabUrl(url) {
    return url.startsWith("lethe://newtab");
  }

  // What the field shows when it is not being edited: empty on a new tab, the Lethe address on a Lethe page.
  function restingAddress() {
    if (internalAddress) {
      return internalAddress;
    }
    return isNewTabUrl(activeTabUrl) ? "" : addressDisplay(activeTabUrl);
  }

  function renderAddressBar() {
    const newTab = !internalAddress && isNewTabUrl(activeTabUrl);
    addressInput.title = internalAddress || (newTab ? "" : activeTabUrl);
    if (document.activeElement !== addressInput) {
      addressInput.value = restingAddress();
    }
    setReloadMode(!internalAddress && activeLoading);
    setSecurityIcon(internalAddress ? "lethe" : newTab ? "search" : activeNav.security);
    btnBack.disabled = !(internalAddress || activeNav.canBack);
    btnForward.disabled = !activeNav.canForward;
    for (const btn of [btnBookmark, btnShare, btnPageActions]) {
      if (btn) {
        btn.disabled = Boolean(internalAddress);
      }
    }
  }

  // FR-SET-14: with Show full URL off, web pages show only the site name until the field is focused.
  function addressDisplay(url) {
    if (showFullUrl || !/^https?:\/\//i.test(url)) {
      return url;
    }
    try {
      return new URL(url).host.replace(/^www\./, "");
    } catch (_) {
      return url;
    }
  }

  function applyNavState(ev) {
    if (ev.tab !== activeTabId) {
      return;
    }
    activeTabUrl = ev.url;
    activeTabTitle = ev.title || ev.url;
    activeLoading = Boolean(ev.loading);
    activeNav = { security: ev.security || "neutral", canBack: ev.can_back, canForward: ev.can_forward };
    renderAddressBar();
  }

  function setFindEmptyState(isEmpty) {
    findCount.hidden = isEmpty;
    btnFindPrev.disabled = isEmpty;
    btnFindNext.disabled = isEmpty;
    if (isEmpty) {
      findBar.classList.remove("no-matches");
    }
  }

  function openFindBar() {
    findBar.hidden = false;
    setFindEmptyState(findInput.value.length === 0);
    findInput.focus();
    findInput.select();
  }

  function closeFindBar() {
    if (findBar.hidden) {
      return;
    }
    findBar.hidden = true;
    findCount.textContent = "0 of 0";
    setFindEmptyState(true);
    send("find_clear");
  }

  // ---- Sidebar width (U-14) and icon sidebar (U-20) ----
  // Dragging the edge asks Rust for a width each frame; letting go saves it. Rust moves the native views and echoes
  // the width back, and only then is it drawn here, so the sidebar's edge and the page beside it move in the same
  // frame instead of one lagging the other. Inside 220-360 the width follows the pointer. A full sidebar pulled
  // under 140 turns into icons (84); icons pulled past 180 open to 220 again. Jumps between the two (and the
  // double-click and keyboard moves) glide over a short ease instead of snapping. The layout swaps between icons
  // and names halfway, when the drawn width crosses 150.
  const SB_DEFAULT = 260;
  const SB_MIN = 220;
  const SB_MAX = 360;
  const SB_ICON = 84;
  const SB_TO_ICON = 140;
  const SB_FROM_ICON = 180;
  const SB_ICON_LAYOUT = 150;
  const SB_GLIDE_MS = 220;
  const sidebarResizer = document.getElementById("sidebar-resizer");
  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
  let sidebarWidth = SB_DEFAULT; // where the sidebar is going (84, or 220 to 360)
  let liveWidth = SB_DEFAULT; // what is drawn, as Rust last laid it out
  let wantWidth = SB_DEFAULT; // the last width asked of Rust
  let iconLayout = false;
  let sidebarDrag = null;
  let sidebarGlide = null;
  let sidebarSendQueued = false;
  let sidebarLocalAt = 0;
  let sidebarFallback = 0;
  let menuRoom = false;

  function sidebarIcons() {
    return sidebarWidth === SB_ICON;
  }

  function normalizedWidth(width) {
    const w = Math.round(Number(width) || SB_DEFAULT);
    return w === SB_ICON ? SB_ICON : Math.min(SB_MAX, Math.max(SB_MIN, w));
  }

  function drawSidebarWidth(width) {
    const w = Math.round(Number(width) || SB_DEFAULT);
    liveWidth = w;
    document.documentElement.style.setProperty("--sidebar-live", `${w}px`);
    const icons = w < SB_ICON_LAYOUT;
    if (icons !== iconLayout) {
      iconLayout = icons;
      document.body.dataset.sidebarIcons = icons ? "true" : "false";
      if (!reduceMotion.matches) {
        // Names and icons swap places: the new layout fades in while the edge keeps moving.
        sidebar.classList.remove("sidebar-morph");
        void sidebar.offsetWidth;
        sidebar.classList.add("sidebar-morph");
      }
    }
  }

  // Where the sidebar is going: the drag thresholds and the values a screen reader hears.
  function setSidebarTarget(width) {
    sidebarWidth = normalizedWidth(width);
    if (sidebarResizer) {
      sidebarResizer.setAttribute("aria-valuenow", String(sidebarWidth));
      sidebarResizer.setAttribute("aria-valuetext", sidebarIcons() ? "Icons only" : `${sidebarWidth} points`);
    }
  }

  function applySidebarWidth(width) {
    setSidebarTarget(width);
    wantWidth = sidebarWidth;
    drawSidebarWidth(sidebarWidth);
  }

  function widthForPointer(x, from) {
    if (from === SB_ICON) {
      return x > SB_FROM_ICON ? Math.min(SB_MAX, Math.max(SB_MIN, Math.round(x))) : SB_ICON;
    }
    if (x < SB_TO_ICON) {
      return SB_ICON;
    }
    return Math.min(SB_MAX, Math.max(SB_MIN, Math.round(x)));
  }

  // Ask Rust for a width. Unsaved widths go at most once a frame; a saved one goes at once.
  function requestSidebarWidth(width, save, now) {
    wantWidth = width;
    sidebarLocalAt = performance.now();
    if (save || now) {
      send("sidebar_resize", { width, save: Boolean(save) });
    } else if (!sidebarSendQueued) {
      sidebarSendQueued = true;
      requestAnimationFrame(() => {
        sidebarSendQueued = false;
        send("sidebar_resize", { width: wantWidth, save: false });
      });
    }
    // Rust answers only when the width changed; if no answer comes, draw where the sidebar is meant to be.
    clearTimeout(sidebarFallback);
    sidebarFallback = setTimeout(() => {
      if (!sidebarDrag && !sidebarGlide && liveWidth !== sidebarWidth) {
        drawSidebarWidth(sidebarWidth);
      }
    }, 400);
  }

  function glideSidebarTo(width, save) {
    setSidebarTarget(width);
    const to = sidebarWidth;
    const from = wantWidth;
    if (sidebarGlide) {
      cancelAnimationFrame(sidebarGlide.raf);
      save = save || sidebarGlide.save;
    }
    if (reduceMotion.matches || Math.abs(to - from) < 2) {
      sidebarGlide = null;
      requestSidebarWidth(to, save, true);
      return;
    }
    const glide = { from, to, t0: performance.now(), save, raf: 0 };
    sidebarGlide = glide;
    const step = (now) => {
      if (sidebarGlide !== glide) {
        return;
      }
      const p = Math.min(1, (now - glide.t0) / SB_GLIDE_MS);
      // Ease in and out: no jolt at the start, a soft landing.
      const eased = p < 0.5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2;
      const w = Math.round(glide.from + (glide.to - glide.from) * eased);
      if (p < 1) {
        requestSidebarWidth(w, false, true);
        glide.raf = requestAnimationFrame(step);
        return;
      }
      sidebarGlide = null;
      requestSidebarWidth(glide.to, glide.save, true);
      // A drag that went on during the glide continues from where the pointer is now.
      if (sidebarDrag && sidebarDrag.pending !== null) {
        const next = sidebarDrag.pending;
        sidebarDrag.pending = null;
        followDrag(next);
      }
    };
    glide.raf = requestAnimationFrame(step);
  }

  function followDrag(target) {
    if (sidebarGlide) {
      sidebarDrag.pending = target;
      return;
    }
    if ((target === SB_ICON) !== sidebarIcons()) {
      glideSidebarTo(target, false);
      return;
    }
    setSidebarTarget(target);
    if (target !== wantWidth) {
      requestSidebarWidth(target, false, false);
    }
  }

  // A menu in the 84-point sidebar does not fit: the chrome view takes the whole window while it is open.
  function anyChromeOverlayOpen() {
    const panel = document.getElementById("panel-overlay");
    return !paletteOverlay.hidden || !overviewOverlay.hidden || Boolean(panel && !panel.hidden);
  }

  function needMenuRoom() {
    if (REGION !== "sidebar" || !sidebarIcons() || sidebarCollapsed || menuRoom) {
      return;
    }
    menuRoom = true;
    send("sidebar_menu", { open: true });
  }

  function releaseMenuRoom() {
    if (!menuRoom) {
      return;
    }
    // Wait a tick: a palette or panel opening right now closes the menu too, and must keep the whole window.
    setTimeout(() => {
      const popover = document.getElementById("profile-popover");
      if (!menuRoom || !contextMenu.hidden || (popover && !popover.hidden)) {
        return;
      }
      menuRoom = false;
      if (!anyChromeOverlayOpen()) {
        send("sidebar_menu", { open: false });
      }
    }, 0);
  }

  window.LetheSidebarRoom = { need: needMenuRoom, release: releaseMenuRoom };

  if (sidebarResizer) {
    sidebarResizer.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0 || sidebarCollapsed) {
        return;
      }
      ev.preventDefault();
      sidebarResizer.setPointerCapture(ev.pointerId);
      sidebarDrag = { id: ev.pointerId, startX: ev.clientX, startW: sidebarWidth, moved: false, pending: null };
      document.body.classList.add("sidebar-resizing");
    });
    sidebarResizer.addEventListener("pointermove", (ev) => {
      if (!sidebarDrag || ev.pointerId !== sidebarDrag.id) {
        return;
      }
      const dx = ev.clientX - sidebarDrag.startX;
      // A click or the first half of a double-click is not a drag.
      if (!sidebarDrag.moved && Math.abs(dx) < 3) {
        return;
      }
      sidebarDrag.moved = true;
      // Follow the edge from where it was grabbed, not the pointer's own x.
      followDrag(widthForPointer(sidebarDrag.startW + dx, sidebarWidth));
    });
    const endDrag = (ev) => {
      if (!sidebarDrag || ev.pointerId !== sidebarDrag.id) {
        return;
      }
      const { moved, pending } = sidebarDrag;
      sidebarDrag = null;
      document.body.classList.remove("sidebar-resizing");
      if (!moved) {
        return;
      }
      if (pending !== null) {
        glideSidebarTo(pending, true);
      } else if (sidebarGlide) {
        sidebarGlide.save = true;
      } else {
        requestSidebarWidth(sidebarWidth, true, true);
      }
    };
    sidebarResizer.addEventListener("pointerup", endDrag);
    sidebarResizer.addEventListener("pointercancel", endDrag);
    sidebarResizer.addEventListener("dblclick", () => glideSidebarTo(SB_DEFAULT, true));
    sidebarResizer.addEventListener("keydown", (ev) => {
      let next = null;
      if (ev.key === "ArrowLeft") {
        next = sidebarIcons() ? SB_ICON : sidebarWidth - 10 < SB_MIN ? SB_ICON : sidebarWidth - 10;
      } else if (ev.key === "ArrowRight") {
        next = sidebarIcons() ? SB_MIN : sidebarWidth + 10;
      } else if (ev.key === "Home") {
        next = SB_ICON;
      } else if (ev.key === "End") {
        next = SB_MAX;
      } else if (ev.key === "Enter") {
        next = SB_DEFAULT;
      }
      if (next !== null) {
        ev.preventDefault();
        glideSidebarTo(next, true);
      }
    });
  }
  applySidebarWidth(SB_DEFAULT);

  function applySidebarState(collapsed, peeking, locked, width) {
    // Rust sends the width it laid the views out at: draw exactly that, so the edge never runs ahead of the page.
    // While this sidebar is being dragged or gliding (or just was), where it is going stays its own.
    if (width !== undefined) {
      const busy = sidebarDrag || sidebarGlide || performance.now() - sidebarLocalAt < 600;
      if (busy) {
        drawSidebarWidth(width);
      } else {
        applySidebarWidth(width);
      }
    }
    if (!peeking) {
      cancelPeekLeave();
    }
    sidebarCollapsed = Boolean(collapsed);
    sidebarPeeking = Boolean(collapsed && peeking);
    document.body.dataset.sidebar = sidebarCollapsed ? "collapsed" : "open";
    document.body.dataset.peek = sidebarPeeking ? "true" : "false";
    document.body.dataset.sidebarLock = locked ? "true" : "false";
    btnSidebarToggle.hidden = Boolean(locked);
    peekTopStrip.hidden = !sidebarPeeking;
    peekBackdrop.hidden = !sidebarPeeking;
    const isExpanded = !sidebarCollapsed || sidebarPeeking;
    btnSidebarToggle.setAttribute("aria-expanded", String(isExpanded));
    btnSidebarToggle.setAttribute("aria-label", isExpanded ? "Hide sidebar" : "Show sidebar");
  }

  function renderOverviewGrid() {
    const q = overviewSearch.value.trim().toLowerCase();
    overviewGrid.replaceChildren();
    const matches = latestTabs.filter((tab) => {
      if (!q) {
        return true;
      }
      return (
        (tab.title || "").toLowerCase().includes(q) ||
        (tab.url || "").toLowerCase().includes(q)
      );
    });
    if (matches.length === 0) {
      const empty = document.createElement("li");
      empty.className = "palette-empty";
      empty.textContent = "No matching tabs";
      overviewGrid.appendChild(empty);
      return;
    }
    for (const tab of matches) {
      const card = document.createElement("li");
      card.className = "overview-card";
      if (tab.id === activeTabId) {
        card.classList.add("active");
      }
      card.addEventListener("click", () => {
        closeOverlays();
        send("tab_activate", { tab: tab.id });
      });

      const top = document.createElement("div");
      top.className = "overview-card-top";
      top.appendChild(makeTabIcon(tab));

      const title = document.createElement("span");
      title.className = "overview-card-title";
      title.textContent = tab.title || tab.url || "New Tab";
      title.title = tab.title || tab.url;
      top.appendChild(title);

      const close = document.createElement("button");
      close.type = "button";
      close.className = "overview-card-close";
      close.setAttribute("aria-label", `Close ${tab.title || tab.url || "tab"}`);
      close.textContent = "×";
      close.addEventListener("click", (ev) => {
        ev.stopPropagation();
        send("tab_close", { tab: tab.id });
      });
      top.appendChild(close);
      card.appendChild(top);

      const url = document.createElement("div");
      url.className = "overview-card-url";
      url.textContent = tab.url;
      url.title = tab.url;
      card.appendChild(url);

      overviewGrid.appendChild(card);
    }
  }

  function openOverview() {
    closeContextMenu();
    if (window.LethePanels) window.LethePanels.closePanel();
    paletteOverlay.hidden = true;
    overviewOverlay.hidden = false;
    overviewSearch.value = "";
    renderOverviewGrid();
    overviewSearch.focus();
  }

  // The first drawing of the palette costs 100 to 200 ms (fonts and styles), so it is drawn once,
  // unseen, soon after start-up.
  let warmingPalette = false;

  function endPaletteWarmUp() {
    if (!warmingPalette) {
      return;
    }
    warmingPalette = false;
    paletteOverlay.hidden = true;
    paletteOverlay.style.visibility = "";
    paletteResults.replaceChildren();
    paletteItems = [];
  }

  function warmUpPalette() {
    if (!paletteOverlay.hidden) {
      return;
    }
    warmingPalette = true;
    paletteOverlay.style.visibility = "hidden";
    renderPaletteGroups([
      { label: "Tabs", items: [{ title: "Aa Bb 123", subtitle: "https://", shortcut: "K", action: {} }] },
    ]);
    paletteOverlay.hidden = false;
    setTimeout(endPaletteWarmUp, 100);
  }

  function openPalette(mode) {
    endPaletteWarmUp();
    closeContextMenu();
    if (window.LethePanels) window.LethePanels.closePanel();
    overviewOverlay.hidden = true;
    paletteOverlay.hidden = false;
    paletteInput.value = "";
    paletteInput.placeholder =
      mode === "new_tab"
        ? "Search or enter URL in new tab..."
        : "Search tabs, history, commands, or enter URL...";
    paletteItems = [];
    paletteSelected = 0;
    paletteInput.focus();
    send("palette_query", { query: "" });
  }

  function closeOverlays() {
    if (hideOverlays()) {
      send("overlay_close");
    }
  }

  function hideOverlays() {
    endPaletteWarmUp();
    let closed = false;
    if (!paletteOverlay.hidden) {
      paletteOverlay.hidden = true;
      paletteResults.replaceChildren();
      paletteItems = [];
      closed = true;
    }
    if (!overviewOverlay.hidden) {
      overviewOverlay.hidden = true;
      overviewGrid.replaceChildren();
      closed = true;
    }
    if (window.LethePanels && window.LethePanels.closePanel()) {
      closed = true;
    }
    return closed;
  }

  function updatePaletteSelection(nextIndex) {
    const rows = paletteResults.querySelectorAll(".palette-row");
    if (rows.length === 0) {
      paletteSelected = 0;
      return;
    }
    paletteSelected = ((nextIndex % rows.length) + rows.length) % rows.length;
    rows.forEach((row, idx) => {
      const sel = idx === paletteSelected;
      row.classList.toggle("selected", sel);
      row.setAttribute("aria-selected", String(sel));
      if (sel) {
        row.scrollIntoView({ block: "nearest" });
      }
    });
  }

  function executePaletteIndex(index, openInNewTab) {
    const item = paletteItems[index];
    if (item) {
      if (item.action && item.action.kind === "run_command" && item.action.id === "copy_url") {
        copyTabUrl(activeTabUrl);
        closeOverlays();
        return;
      }
      closeOverlays();
      send("palette_execute", { action: item.action, new_tab: Boolean(openInNewTab) });
      return;
    }
    const q = paletteInput.value.trim();
    if (q) {
      closeOverlays();
      send("palette_execute", {
        action: { kind: "navigate", input: q },
        new_tab: Boolean(openInNewTab),
      });
    }
  }

  function renderPaletteGroups(groups) {
    paletteResults.replaceChildren();
    paletteItems = [];
    if (!Array.isArray(groups) || groups.length === 0) {
      const empty = document.createElement("div");
      empty.className = "palette-empty";
      empty.textContent = "No results";
      paletteResults.appendChild(empty);
      return;
    }
    for (const group of groups) {
      const header = document.createElement("div");
      header.className = "palette-group-label";
      header.textContent = group.label;
      paletteResults.appendChild(header);

      for (const item of group.items || []) {
        const idx = paletteItems.length;
        paletteItems.push(item);

        const row = document.createElement("button");
        row.type = "button";
        row.className = "palette-row";
        row.setAttribute("role", "option");
        row.setAttribute("aria-selected", String(idx === 0));
        if (idx === 0) {
          row.classList.add("selected");
        }

        const main = document.createElement("span");
        main.className = "palette-row-main";
        const title = document.createElement("span");
        title.className = "palette-row-title";
        title.textContent = item.title;
        title.title = item.title;
        main.appendChild(title);

        if (item.subtitle) {
          const sub = document.createElement("span");
          sub.className = "palette-row-sub";
          sub.textContent = item.subtitle;
          sub.title = item.subtitle;
          main.appendChild(sub);
        }
        row.appendChild(main);

        if (item.shortcut) {
          const sc = document.createElement("span");
          sc.className = "palette-shortcut";
          sc.textContent = item.shortcut;
          row.appendChild(sc);
        }

        row.addEventListener("mouseenter", () => updatePaletteSelection(idx));
        row.addEventListener("click", (ev) => executePaletteIndex(idx, ev.metaKey));
        paletteResults.appendChild(row);
      }
    }
    paletteSelected = 0;
  }

  function applyAutocomplete(suggestion) {
    if (!suggestion || document.activeElement !== addressInput) {
      return;
    }
    const cur = addressInput.value;
    if (cur.trimStart().toLowerCase() !== suggestion.prefix.toLowerCase()) {
      return;
    }
    lastAutocompleteFull = suggestion.full_url;
    addressInput.value = cur + suggestion.suffix;
    addressInput.setSelectionRange(cur.length, cur.length + suggestion.suffix.length);
  }

  window.LetheTree.init({
    send,
    showMenu,
    globe: makeGlobeSvg,
    sectionChanged: syncDivider,
    draggedTab: () => (dragState ? latestTabs.find((t) => t.id === dragState.tabId) : null),
    saveTab: (tab, folder) =>
      send("bookmark_save", { title: tab.title || tab.url, url: tab.url, folder_id: folder, new_folder: null }),
    endTabDrag: () => {
      dragState = null;
      clearDragVisuals();
    },
  });

  window.lethe = {
    onEvent(ev) {
      if (!ev || typeof ev !== "object") {
        return;
      }
      if (REGION === "toolbar" && !TOOLBAR_EVENTS.has(ev.type)) {
        return;
      }
      if (ev.type === "update_banner") {
        const banner = document.getElementById("update-banner");
        banner.hidden = !ev.version;
        document.getElementById("update-text").textContent = ev.version ? `Lethe ${ev.version} is available` : "";
        return;
      }
      if (ev.type === "address_bar_position") {
        document.body.dataset.addr = ev.top ? "top" : "sidebar";
        return;
      }
      if (ev.type === "settings_state") {
        const full = !(ev.settings && ev.settings.appearance && ev.settings.appearance.show_full_url === false);
        if (full !== showFullUrl) {
          showFullUrl = full;
          if (document.activeElement !== addressInput && activeTabUrl) {
            addressInput.value = restingAddress();
          }
        }
      }
      if (ev.type === "tab_memory") {
        const item = document.querySelector(`.tab-item[data-tab-id="${ev.tab}"]`);
        if (item) {
          if (!item.dataset.title) item.dataset.title = item.title;
          const text = `${item.dataset.title}\n${(ev.bytes / 1048576).toFixed(0)} MB`;
          item.title = text;
          const label = item.querySelector(".tab-title");
          if (label) label.title = text;
        }
        return;
      }
      if (ev.type === "tabs_changed") {
        window.LetheTree.learnIcons(ev.tabs || []);
        renderTabs(ev.tabs || [], ev.active ?? null);
        if (!overviewOverlay.hidden) {
          renderOverviewGrid();
        }
      } else if (ev.type === "bookmark_tree") {
        window.LetheTree.show(ev);
      } else if (ev.type === "sidebar_state") {
        applySidebarState(ev.collapsed, ev.peeking, ev.locked, ev.width);
      } else if (ev.type === "window_fullscreen") {
        document.body.dataset.fullscreen = ev.active ? "true" : "false";
        const zoomBtn = document.getElementById("btn-win-zoom");
        const zoomLabel = ev.active ? "Exit full screen" : "Enter full screen";
        zoomBtn.setAttribute("aria-label", zoomLabel);
      } else if (ev.type === "window_focus") {
        document.body.dataset.windowActive = ev.active ? "true" : "false";
        window.LethePanels?.handleEvent(ev);
      } else if (ev.type === "internal_page") {
        internalAddress = ev.address || null;
        renderAddressBar();
      } else if (ev.type === "close_panels") {
        hideOverlays();
      } else if (ev.type === "nav_state") {
        applyNavState(ev);
      } else if (ev.type === "focus_address_bar") {
        addressInput.focus();
        addressInput.select();
      } else if (ev.type === "open_find_bar") {
        openFindBar();
      } else if (ev.type === "open_palette") {
        openPalette(ev.mode || "default");
      } else if (ev.type === "open_overview") {
        openOverview();
      } else if (ev.type === "palette_results") {
        renderPaletteGroups(ev.groups || []);
      } else if (ev.type === "close_overlays") {
        closeOverlays();
      } else if (ev.type === "autocomplete_suggestion") {
        applyAutocomplete(ev.suggestion || null);
      } else if (ev.type === "find_result") {
        if (ev.tab === activeTabId) {
          const isEmpty = !ev.query;
          setFindEmptyState(isEmpty);
          if (!isEmpty) {
            findCount.textContent = `${ev.active_match} of ${ev.total_matches}`;
            findBar.classList.toggle("no-matches", ev.total_matches === 0);
          }
        }
      } else if (window.LethePanels && window.LethePanels.handleEvent(ev)) {
        if (ev.type === "open_panel") {
          paletteOverlay.hidden = true;
          overviewOverlay.hidden = true;
        }
      }
    },
  };

  addressForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    const typed = addressInput.value.trim();
    if (!typed) {
      return;
    }
    const input =
      lastAutocompleteFull &&
      addressInput.selectionStart === addressInput.selectionEnd &&
      lastAutocompleteFull.includes(typed)
        ? lastAutocompleteFull
        : typed;
    lastAutocompleteFull = null;
    send("navigate", { input });
    addressInput.blur();
  });

  addressInput.addEventListener("focus", () => {
    if (!showFullUrl && !internalAddress && !isNewTabUrl(activeTabUrl) && addressInput.value !== activeTabUrl) {
      addressInput.value = activeTabUrl;
      addressInput.select();
    }
  });

  addressInput.addEventListener("blur", () => {
    if (activeTabUrl && (!showFullUrl || internalAddress || isNewTabUrl(activeTabUrl))) {
      addressInput.value = restingAddress();
    }
  });

  addressInput.addEventListener("input", (ev) => {
    const val = addressInput.value;
    const isDelete = Boolean(ev && ev.inputType && ev.inputType.startsWith("delete"));
    lastAutocompleteFull = null;
    if (!isDelete && val.trim().length >= 2) {
      send("autocomplete_query", { prefix: val });
    }
  });

  addressInput.addEventListener("keydown", (ev) => {
    const hasInlineSelection =
      addressInput.selectionStart !== null &&
      addressInput.selectionEnd !== null &&
      addressInput.selectionStart < addressInput.selectionEnd;
    if ((ev.key === "Tab" || ev.key === "ArrowRight") && hasInlineSelection) {
      ev.preventDefault();
      const end = addressInput.value.length;
      addressInput.setSelectionRange(end, end);
      return;
    }
    if (ev.key === "Escape") {
      lastAutocompleteFull = null;
      addressInput.value = internalAddress || isNewTabUrl(activeTabUrl) ? restingAddress() : activeTabUrl;
      addressInput.blur();
      send("focus_content");
    }
  });

  paletteInput.addEventListener("input", () => {
    send("palette_query", { query: paletteInput.value });
  });

  paletteInput.addEventListener("keydown", (ev) => {
    if (ev.key === "ArrowDown") {
      ev.preventDefault();
      updatePaletteSelection(paletteSelected + 1);
    } else if (ev.key === "ArrowUp") {
      ev.preventDefault();
      updatePaletteSelection(paletteSelected - 1);
    } else if (ev.key === "Enter") {
      ev.preventDefault();
      executePaletteIndex(paletteSelected, ev.metaKey);
    } else if (ev.key === "Escape") {
      ev.preventDefault();
      closeOverlays();
      send("focus_content");
    }
  });

  paletteOverlay.addEventListener("click", (ev) => {
    if (ev.target === paletteOverlay) {
      closeOverlays();
    }
  });

  overviewSearch.addEventListener("input", renderOverviewGrid);
  overviewSearch.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      closeOverlays();
      send("focus_content");
    } else if (ev.key === "Enter") {
      const firstCard = overviewGrid.querySelector(".overview-card");
      if (firstCard) {
        ev.preventDefault();
        firstCard.click();
      }
    }
  });
  btnOverviewClose.addEventListener("click", () => {
    closeOverlays();
    send("focus_content");
  });
  overviewOverlay.addEventListener("click", (ev) => {
    if (ev.target === overviewOverlay) {
      closeOverlays();
    }
  });

  findInput.addEventListener("input", () => {
    const q = findInput.value;
    setFindEmptyState(q.length === 0);
    send("find_query", { query: q, case_sensitive: findCaseSensitive });
  });

  if (btnFindCase) {
    btnFindCase.addEventListener("click", () => {
      findCaseSensitive = !findCaseSensitive;
      btnFindCase.setAttribute("aria-pressed", String(findCaseSensitive));
      if (findInput.value) {
        send("find_query", { query: findInput.value, case_sensitive: findCaseSensitive });
      }
    });
  }

  findInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      send(ev.shiftKey ? "find_prev" : "find_next");
    } else if (ev.key === "Escape") {
      ev.preventDefault();
      closeFindBar();
    }
  });

  btnFindPrev.addEventListener("click", () => send("find_prev"));
  btnFindNext.addEventListener("click", () => send("find_next"));
  btnFindClose.addEventListener("click", closeFindBar);

  btnBack.addEventListener("click", () => send("nav_back"));
  btnForward.addEventListener("click", () => send("nav_forward"));
  btnReload.addEventListener("click", () => send(activeLoading ? "stop" : "reload"));
  btnSidebarToggle.addEventListener("click", () => send("sidebar_toggle"));
  // Native full screen hides the system window buttons, so the peek card draws them (Figma 17:12429 Window Controls).
  document.getElementById("btn-win-close").addEventListener("click", () => send("window_control", { action: "close" }));
  document.getElementById("btn-win-min").addEventListener("click", () => {
    if (document.body.dataset.fullscreen !== "true") send("window_control", { action: "minimize" });
  });
  // Like the system button: Option-click fills the screen instead of entering full screen.
  document.getElementById("btn-win-zoom").addEventListener("click", (ev) => {
    const maximize = ev.altKey && document.body.dataset.fullscreen !== "true";
    send("window_control", { action: maximize ? "maximize" : "zoom" });
  });
  btnNewTab.addEventListener("click", () => send("tab_new", { url: null }));
  document.getElementById("btn-update-open").addEventListener("click", () => send("update_banner_open"));
  document.getElementById("btn-update-dismiss").addEventListener("click", () => send("update_banner_dismiss"));
  securityIcon.addEventListener("click", () => {
    // Lethe's own pages and a new tab have no site to describe.
    if (!internalAddress && !isNewTabUrl(activeTabUrl)) {
      send("open_panel", { panel: "site_info" });
    }
  });
  if (btnBookmark) {
    btnBookmark.addEventListener("click", () => send("bookmark_popover_open", {}));
  }
  if (btnDownloads) {
    btnDownloads.addEventListener("click", () =>
      send("open_panel", REGION === "toolbar" ? { panel: "downloads", section: "toolbar" } : { panel: "downloads" }),
    );
  }
  if (btnPageActions) {
    btnPageActions.addEventListener("click", () => send("open_panel", { panel: "page_actions" }));
  }
  if (btnHistory) {
    btnHistory.addEventListener("click", () => send("open_panel", { panel: "history" }));
  }
  if (btnShare) {
    btnShare.addEventListener("click", () => send("open_panel", { panel: "share" }));
  }
  if (btnSettings) {
    btnSettings.addEventListener("click", () => send("open_panel", { panel: "settings" }));
  }
  window.LetheChromeOpenFind = openFindBar;
  if (window.LethePanels) {
    window.LethePanels.init({
      send,
      getActiveUrl: () => activeTabUrl,
      getActiveTitle: () => activeTabTitle,
      closeAll: closeOverlays,
    });
  }

  sidebar.addEventListener("mousemove", (ev) => {
    if (sidebarCollapsed && !sidebarPeeking && ev.clientX <= 12) {
      send("sidebar_peek", { peeking: true });
    }
  });
  // Leaving plays the slide-out first (160ms); only then does the native view shrink back to the toolbar.
  const PEEK_LEAVE_MS = 160;
  let peekLeaveTimer = null;
  function dismissPeek() {
    if (!sidebarCollapsed || !sidebarPeeking || !contextMenu.hidden || dragState) {
      return;
    }
    if (peekLeaveTimer !== null) {
      return;
    }
    document.body.dataset.peekLeaving = "true";
    peekLeaveTimer = setTimeout(() => {
      peekLeaveTimer = null;
      send("sidebar_peek", { peeking: false });
    }, PEEK_LEAVE_MS);
  }
  function cancelPeekLeave() {
    if (peekLeaveTimer !== null) {
      clearTimeout(peekLeaveTimer);
      peekLeaveTimer = null;
    }
    delete document.body.dataset.peekLeaving;
  }
  // A short grace period keeps the card from flickering when the pointer briefly crosses the backdrop.
  let peekDismissTimer = null;
  function cancelPeekDismiss() {
    if (peekDismissTimer !== null) {
      clearTimeout(peekDismissTimer);
      peekDismissTimer = null;
    }
  }
  // The pointer counts as "on the card" by geometry, not by hover events: while the card slides in under a
  // stationary pointer WebKit sends no mouseenter, so events alone would dismiss a card the pointer is already on.
  const pointer = { x: -1, y: -1 };
  document.addEventListener(
    "mousemove",
    (ev) => {
      pointer.x = ev.clientX;
      pointer.y = ev.clientY;
    },
    true,
  );
  function pointerInPeekZone() {
    const card = document.querySelector(".sidebar-body");
    if (!card) {
      return false;
    }
    const slop = 12;
    // offset* ignores the running transform, so this is the card's settled rectangle.
    const left = 0;
    const top = card.offsetTop - slop;
    const right = card.offsetLeft + card.offsetWidth + slop;
    const bottom = card.offsetTop + card.offsetHeight + slop;
    return pointer.x >= left && pointer.x <= right && pointer.y >= top && pointer.y <= bottom;
  }
  function schedulePeekDismiss() {
    if (pointerInPeekZone()) {
      cancelPeekDismiss();
      return;
    }
    if (peekDismissTimer !== null) {
      return;
    }
    peekDismissTimer = setTimeout(() => {
      peekDismissTimer = null;
      if (!pointerInPeekZone()) {
        dismissPeek();
      }
    }, 160);
  }
  const sidebarBody = document.querySelector(".sidebar-body");
  if (sidebarBody) {
    sidebarBody.addEventListener("mouseenter", cancelPeekDismiss);
    sidebarBody.addEventListener("mousemove", cancelPeekDismiss);
  }
  peekBackdrop.addEventListener("mousemove", schedulePeekDismiss);
  peekBackdrop.addEventListener("click", () => {
    cancelPeekDismiss();
    dismissPeek();
  });
  // Only a real exit dismisses: a mouseleave reported while the pointer is still inside the window (for example when the
  // window loses focus) must not close the card under the pointer.
  document.addEventListener("mouseleave", (ev) => {
    const inside =
      ev.clientX > 1 && ev.clientY > 1 && ev.clientX < window.innerWidth - 1 && ev.clientY < window.innerHeight - 1;
    if (inside && pointerInPeekZone()) {
      return;
    }
    dismissPeek();
  });

  pinnedSection.addEventListener("dragover", (ev) => {
    if (!dragState) {
      return;
    }
    ev.preventDefault();
    pinnedSection.classList.add("drop-over");
  });
  pinnedSection.addEventListener("dragleave", (ev) => {
    if (!pinnedSection.contains(ev.relatedTarget)) {
      pinnedSection.classList.remove("drop-over");
    }
  });
  pinnedSection.addEventListener("drop", (ev) => {
    if (!dragState) {
      return;
    }
    ev.preventDefault();
    const dragged = dragState.tabId;
    dragState = null;
    clearDragVisuals();
    const pinnedCount = latestTabs.filter((t) => Boolean(t.pinned)).length;
    send("tab_move", { tab: dragged, pinned: true, index: pinnedCount });
  });

  tabList.addEventListener("dragover", (ev) => {
    if (!dragState) {
      return;
    }
    ev.preventDefault();
  });
  tabList.addEventListener("drop", (ev) => {
    if (!dragState) {
      return;
    }
    ev.preventDefault();
    const dragged = dragState.tabId;
    dragState = null;
    clearDragVisuals();
    const normalCount = latestTabs.filter((t) => !t.pinned).length;
    send("tab_move", { tab: dragged, pinned: false, index: normalCount });
  });

  document.addEventListener("click", (ev) => {
    if (!contextMenu.hidden && !contextMenu.contains(ev.target)) {
      closeContextMenu();
    }
  });
  window.addEventListener("blur", closeContextMenu);
  document.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape" && window.LethePanels && window.LethePanels.isOpen()) {
      ev.preventDefault();
      closeOverlays();
      return;
    }
    if (contextMenu.hidden) {
      return;
    }
    const buttons = Array.from(contextMenu.querySelectorAll(".context-menu-btn"));
    const idx = buttons.indexOf(document.activeElement);
    if (ev.key === "Escape") {
      ev.preventDefault();
      closeContextMenu();
    } else if (ev.key === "ArrowDown" && buttons.length > 0) {
      ev.preventDefault();
      buttons[(idx + 1 + buttons.length) % buttons.length].focus();
    } else if (ev.key === "ArrowUp" && buttons.length > 0) {
      ev.preventDefault();
      buttons[(idx - 1 + buttons.length) % buttons.length].focus();
    }
  });

  // The toolbar view is announced by its page load; only the sidebar view runs the app start-up.
  if (REGION === "sidebar") {
    send("chrome_ready", { fcp_ms: null });
    send("bookmark_tree_query");
    setTimeout(warmUpPalette, 400);
  }
  if (REGION === "sidebar" && typeof PerformanceObserver !== "undefined") {
    let fcpSent = false;
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        if (!fcpSent && entry.name === "first-contentful-paint") {
          fcpSent = true;
          send("chrome_ready", { fcp_ms: entry.startTime });
        }
      }
    }).observe({ type: "paint", buffered: true });
  }
})();
