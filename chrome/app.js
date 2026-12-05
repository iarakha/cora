(() => {
  let nextSeq = 1;
  let activeTabUrl = "";
  let activeTabId = null;

  const addressForm = document.getElementById("address-form");
  const addressInput = document.getElementById("address-input");
  const findBar = document.getElementById("find-bar");
  const findInput = document.getElementById("find-input");
  const findCount = document.getElementById("find-count");
  const btnFindPrev = document.getElementById("btn-find-prev");
  const btnFindNext = document.getElementById("btn-find-next");
  const btnFindClose = document.getElementById("btn-find-close");
  const btnBack = document.getElementById("btn-back");
  const btnForward = document.getElementById("btn-forward");
  const btnReload = document.getElementById("btn-reload");
  const btnNewTab = document.getElementById("btn-new-tab");
  const tabList = document.getElementById("tab-list");

  function send(cmd, args) {
    const payload = { v: 1, id: nextSeq++, cmd };
    if (args !== undefined) {
      payload.args = args;
    }
    window.ipc.postMessage(JSON.stringify(payload));
  }

  function renderTabs(tabs, active) {
    activeTabId = active;
    tabList.replaceChildren();
    for (const tab of tabs) {
      const li = document.createElement("li");
      li.className = "tab-item";
      if (tab.id === active) {
        li.classList.add("active");
        activeTabUrl = tab.url;
        if (document.activeElement !== addressInput) {
          addressInput.value = tab.url;
        }
      }
      if (tab.loading) {
        li.classList.add("loading");
      }
      li.setAttribute("role", "tab");
      li.setAttribute("aria-selected", String(tab.id === active));
      li.addEventListener("click", () => send("tab_activate", { tab: tab.id }));

      const dot = document.createElement("span");
      dot.className = "tab-dot";
      li.appendChild(dot);

      const title = document.createElement("span");
      title.className = "tab-title";
      title.textContent = tab.title || tab.url || "New Tab";
      title.title = tab.url;
      li.appendChild(title);

      const close = document.createElement("button");
      close.className = "tab-close";
      close.type = "button";
      close.setAttribute("aria-label", "Close tab");
      close.textContent = "×";
      close.addEventListener("click", (ev) => {
        ev.stopPropagation();
        send("tab_close", { tab: tab.id });
      });
      li.appendChild(close);

      tabList.appendChild(li);
    }
  }

  function applyNavState(ev) {
    if (ev.tab !== activeTabId) {
      return;
    }
    activeTabUrl = ev.url;
    if (document.activeElement !== addressInput) {
      addressInput.value = ev.url;
    }
    btnBack.disabled = !ev.can_back;
    btnForward.disabled = !ev.can_forward;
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

  window.cora = {
    onEvent(ev) {
      if (!ev || typeof ev !== "object") {
        return;
      }
      if (ev.type === "tabs_changed") {
        renderTabs(ev.tabs || [], ev.active ?? null);
      } else if (ev.type === "nav_state") {
        applyNavState(ev);
      } else if (ev.type === "focus_address_bar") {
        addressInput.focus();
        addressInput.select();
      } else if (ev.type === "open_find_bar") {
        openFindBar();
      } else if (ev.type === "find_result") {
        if (ev.tab === activeTabId) {
          const isEmpty = !ev.query;
          setFindEmptyState(isEmpty);
          if (!isEmpty) {
            findCount.textContent = `${ev.active_match} of ${ev.total_matches}`;
            findBar.classList.toggle("no-matches", ev.total_matches === 0);
          }
        }
      }
    },
  };

  addressForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    const input = addressInput.value.trim();
    if (!input) {
      return;
    }
    send("navigate", { input });
    addressInput.blur();
  });

  addressInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      addressInput.value = activeTabUrl;
      addressInput.blur();
      send("focus_content");
    }
  });

  findInput.addEventListener("input", () => {
    const q = findInput.value;
    setFindEmptyState(q.length === 0);
    send("find_query", { query: q, case_sensitive: false });
  });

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
  btnReload.addEventListener("click", () => send("reload"));
  btnNewTab.addEventListener("click", () => send("tab_new", { url: null }));

  send("chrome_ready", { fcp_ms: null });
  if (typeof PerformanceObserver !== "undefined") {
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
