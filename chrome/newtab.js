(() => {
  const STORAGE_KEY = "lethe_newtab_favorites_v1";
  const DEFAULT_FAVORITES = [
    { title: "Example", url: "https://example.com/", icon: "compass" },
    { title: "Rust Docs", url: "https://doc.rust-lang.org/", icon: "book" },
    { title: "Wikipedia", url: "https://www.wikipedia.org/", icon: "globe" },
    { title: "GitHub", url: "https://github.com/", icon: "code" },
    { title: "MDN Web", url: "https://developer.mozilla.org/", icon: "terminal" },
    { title: "DuckDuckGo", url: "https://duckduckgo.com/", icon: "search" },
  ];

  const ICONS = {
    compass: [
      "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z",
      "m16.24 7.76-2.12 6.36-6.36 2.12 2.12-6.36 6.36-2.12Z",
    ],
    book: [
      "M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2Z",
      "M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7Z",
    ],
    globe: [
      "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z",
      "M2 12h20",
      "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20Z",
    ],
    code: ["m18 16 4-4-4-4", "m6 8-4 4 4 4", "m14.5 4-5 16"],
    terminal: ["m4 17 6-6-6-6", "M12 19h8"],
    search: ["M11 3a8 8 0 1 0 0 16 8 8 0 0 0 0-16Z", "m21 21-4.3-4.3"],
  };

  const clockEl = document.getElementById("nt-clock");
  const greetingEl = document.getElementById("nt-greeting");
  const searchForm = document.getElementById("nt-search-form");
  const searchInput = document.getElementById("nt-search-input");
  const favGrid = document.getElementById("nt-favorites");
  const editScrim = document.getElementById("nt-edit-scrim");
  const editForm = document.getElementById("nt-edit-form");
  const editTitle = document.getElementById("nt-edit-title");
  const editUrl = document.getElementById("nt-edit-url");
  const editError = document.getElementById("nt-edit-error");
  const editCancel = document.getElementById("nt-edit-cancel");

  let editingIdx = null;
  let favorites = loadFavorites();

  function loadFavorites() {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed) && parsed.length === 6) {
          return parsed;
        }
      }
    } catch (_err) {}
    return DEFAULT_FAVORITES.map((item) => ({ ...item }));
  }

  function saveFavorites() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(favorites));
    } catch (_err) {}
  }

  function updateClock() {
    const now = new Date();
    const hh = String(now.getHours()).padStart(2, "0");
    const mm = String(now.getMinutes()).padStart(2, "0");
    clockEl.textContent = `${hh}:${mm}`;
    const h = now.getHours();
    greetingEl.textContent =
      h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
  }

  function makeIcon(name) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    for (const d of ICONS[name] || ICONS.globe) {
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    return svg;
  }

  function renderFavorites() {
    favGrid.replaceChildren();
    favorites.forEach((fav, idx) => {
      const li = document.createElement("li");
      li.className = "fav-card";

      const link = document.createElement("a");
      link.className = "fav-link";
      link.href = fav.url;

      const box = document.createElement("span");
      box.className = "fav-icon-box";
      box.appendChild(makeIcon(fav.icon));
      link.appendChild(box);

      const label = document.createElement("span");
      label.className = "fav-name";
      label.textContent = fav.title;
      label.title = fav.url;
      link.appendChild(label);

      const editBtn = document.createElement("button");
      editBtn.type = "button";
      editBtn.className = "fav-edit-btn";
      editBtn.title = "Edit shortcut";
      editBtn.setAttribute("aria-label", `Edit ${fav.title}`);
      const ns = "http://www.w3.org/2000/svg";
      const svg = document.createElementNS(ns, "svg");
      svg.setAttribute("viewBox", "0 0 24 24");
      svg.setAttribute("aria-hidden", "true");
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", "M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z");
      svg.appendChild(p);
      editBtn.appendChild(svg);
      editBtn.addEventListener("click", (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        openEditor(idx);
      });

      li.appendChild(link);
      li.appendChild(editBtn);
      favGrid.appendChild(li);
    });
  }

  function openEditor(idx) {
    editingIdx = idx;
    const fav = favorites[idx];
    editTitle.value = fav.title;
    editUrl.value = fav.url;
    editError.hidden = true;
    editError.textContent = "";
    editScrim.hidden = false;
    editTitle.focus();
  }

  function closeEditor() {
    editingIdx = null;
    editScrim.hidden = true;
  }

  function validateHttpUrl(raw) {
    const trimmed = raw.trim();
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol === "http:" || parsed.protocol === "https:") {
        return parsed.toString();
      }
    } catch (_err) {}
    return null;
  }

  searchForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    const raw = searchInput.value.trim();
    if (!raw) {
      return;
    }
    const direct = validateHttpUrl(raw);
    if (direct) {
      window.location.href = direct;
    } else if (/^[^\s]+\.[^\s]+$/.test(raw)) {
      window.location.href = `https://${raw}`;
    } else {
      const template = window.LETHE_SEARCH || "https://www.google.com/search?q={query}";
      window.location.href = template.replace(/\{(query|searchTerms)\}/g, encodeURIComponent(raw));
    }
  });

  editForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    if (editingIdx === null) {
      return;
    }
    const valid = validateHttpUrl(editUrl.value);
    if (!valid) {
      editError.textContent = "Enter a valid http:// or https:// URL";
      editError.hidden = false;
      return;
    }
    const name = editTitle.value.trim() || valid;
    favorites[editingIdx] = { ...favorites[editingIdx], title: name, url: valid };
    saveFavorites();
    renderFavorites();
    closeEditor();
  });

  editCancel.addEventListener("click", closeEditor);
  editScrim.addEventListener("click", (ev) => {
    if (ev.target === editScrim) {
      closeEditor();
    }
  });
  document.addEventListener("keydown", (ev) => {
    if (!editScrim.hidden && ev.key === "Escape") {
      closeEditor();
    }
  });

  updateClock();
  setInterval(updateClock, 15000);
  renderFavorites();
})();
