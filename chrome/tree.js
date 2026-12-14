// The bookmark tree in the sidebar (FR-BKM-04). The data comes from `bookmark_tree`; this file
// only draws it and sends what the person did back.
(() => {
  const section = document.getElementById("bm-section");
  const header = document.getElementById("bm-header");
  const tree = document.getElementById("bm-tree");
  const SVG = "http://www.w3.org/2000/svg";
  const CHEVRON = ["m9 18 6-6-6-6"];
  const FOLDER = ["M4 20a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2Z"];

  let host = null; // what app.js lends: send, globe, showMenu, draggedTab, endTabDrag
  let folders = [];
  let bookmarks = [];
  let root = null; // the default folder: its contents sit at the top level
  let expanded = false;
  let open = new Set();
  let drag = null; // { kind: "folder" | "bookmark", id }
  let editing = null; // { kind: "folder" | "bookmark" | "new", id, parent }
  const icons = new Map(); // site host name to favicon, learned from open tabs

  function svg(paths, cls) {
    const el = document.createElementNS(SVG, "svg");
    el.setAttribute("viewBox", "0 0 24 24");
    el.setAttribute("class", cls);
    el.setAttribute("aria-hidden", "true");
    for (const d of paths) {
      const path = document.createElementNS(SVG, "path");
      path.setAttribute("d", d);
      el.appendChild(path);
    }
    return el;
  }

  function hostName(url) {
    try {
      return new URL(url).hostname;
    } catch {
      return "";
    }
  }

  const atTop = (parent) => parent === null || parent === root;
  const childFolders = (parent) =>
    folders.filter((f) => f.id !== root && (parent === null ? atTop(f.parent_id) : f.parent_id === parent));
  const childBookmarks = (parent) =>
    bookmarks.filter((b) => (parent === null ? atTop(b.folder_id) : b.folder_id === parent));

  /** `id` and every folder inside it. */
  function subtree(id) {
    const ids = new Set([id]);
    let grew = true;
    while (grew) {
      grew = false;
      for (const f of folders) {
        if (!ids.has(f.id) && ids.has(f.parent_id)) {
          ids.add(f.id);
          grew = true;
        }
      }
    }
    return ids;
  }

  function saveView() {
    host.send("bookmark_tree_view", { expanded, open: [...open] });
  }

  function toggle(id, wanted) {
    const next = wanted ?? !open.has(id);
    if (next === open.has(id)) return;
    if (next) open.add(id);
    else open.delete(id);
    saveView();
    render();
    tree.querySelector(`[data-folder="${id}"]`)?.focus();
  }

  function startEdit(next) {
    editing = next;
    if (!expanded) {
      expanded = true;
      saveView();
    }
    if (next.kind === "new" && next.parent !== null && !open.has(next.parent)) {
      open.add(next.parent);
      saveView();
    }
    render();
  }

  function nameField(value, label, commit) {
    const input = document.createElement("input");
    input.className = "bm-input";
    input.value = value;
    input.maxLength = 200;
    input.setAttribute("aria-label", label);
    let done = false;
    const finish = (save) => {
      if (done) return;
      done = true;
      const name = input.value.trim();
      editing = null;
      if (save && name && name !== value) commit(name);
      render();
    };
    input.addEventListener("keydown", (ev) => {
      ev.stopPropagation();
      if (ev.key === "Enter") finish(true);
      else if (ev.key === "Escape") finish(false);
    });
    input.addEventListener("blur", () => finish(false));
    input.addEventListener("click", (ev) => ev.stopPropagation());
    queueMicrotask(() => {
      input.focus();
      input.select();
    });
    return input;
  }

  function deleteFolder(folder, x, y) {
    const ids = subtree(folder.id);
    const count = bookmarks.filter((b) => ids.has(b.folder_id)).length + ids.size - 1;
    const remove = () => host.send("bookmark_folder_delete", { id: folder.id });
    if (count === 0) {
      remove();
      return;
    }
    host.showMenu(
      [
        { label: `Delete folder and ${count} ${count === 1 ? "item" : "items"}`, onClick: remove },
        { label: "Cancel", onClick: () => {} },
      ],
      x,
      y,
    );
  }

  function folderMenu(folder, x, y) {
    host.showMenu(
      [
        { label: "New bookmark folder", onClick: () => startEdit({ kind: "new", parent: folder.id }) },
        { label: "Rename", onClick: () => startEdit({ kind: "folder", id: folder.id }) },
        { separator: true },
        { label: "Delete", onClick: () => deleteFolder(folder, x, y) },
      ],
      x,
      y,
    );
  }

  function bookmarkMenu(bookmark, x, y) {
    host.showMenu(
      [
        { label: "Open in new tab", onClick: () => host.send("tab_new", { url: bookmark.url }) },
        { label: "Rename", onClick: () => startEdit({ kind: "bookmark", id: bookmark.id }) },
        { separator: true },
        { label: "Delete", onClick: () => host.send("bookmark_remove", { id: bookmark.id, url: null }) },
      ],
      x,
      y,
    );
  }

  /** Where a drop on `target` would put the dragged thing, or null when it cannot go there. */
  function dropPlan(target, ev, row) {
    const tab = host.draggedTab();
    if (!drag && !tab) return null;
    const folder = target.kind === "folder" ? target.item : null;
    const parent = target.kind === "bookmark" ? target.item.folder_id : (folder?.id ?? null);
    if (tab) {
      return { mark: "into", run: () => host.saveTab(tab, parent ?? root) };
    }
    if (drag.kind === "folder") {
      const moving = subtree(drag.id);
      const rect = row.getBoundingClientRect();
      const above = folder && ev.clientY - rect.top < rect.height / 3;
      const into = above ? folder.parent_id : parent;
      if (moving.has(into) || (folder && folder.id === drag.id)) return null;
      return {
        mark: above ? "before" : "into",
        run: () =>
          host.send("bookmark_folder_move", {
            id: drag.id,
            parent: into === root ? null : into,
            before: above ? folder.id : null,
          }),
      };
    }
    const before = target.kind === "bookmark" ? target.item.id : null;
    if (before === drag.id) return null;
    return {
      mark: before === null ? "into" : "before",
      run: () => host.send("bookmark_move", { id: drag.id, folder_id: parent ?? root, before }),
    };
  }

  function clearMarks() {
    for (const el of section.querySelectorAll(".drop-into, .drop-before")) {
      el.classList.remove("drop-into", "drop-before");
    }
  }

  function acceptDrops(row, target) {
    row.addEventListener("dragover", (ev) => {
      const plan = dropPlan(target, ev, row);
      if (!plan) return;
      ev.preventDefault();
      ev.stopPropagation();
      clearMarks();
      row.classList.add(`drop-${plan.mark}`);
    });
    row.addEventListener("dragleave", () => row.classList.remove("drop-into", "drop-before"));
    row.addEventListener("drop", (ev) => {
      const plan = dropPlan(target, ev, row);
      if (!plan) return;
      ev.preventDefault();
      ev.stopPropagation();
      clearMarks();
      plan.run();
      drag = null;
      host.endTabDrag();
    });
  }

  function draggable(row, kind, id) {
    row.draggable = true;
    row.addEventListener("dragstart", (ev) => {
      drag = { kind, id };
      ev.stopPropagation();
      ev.dataTransfer.effectAllowed = "move";
      ev.dataTransfer.setData("text/plain", `${kind}:${id}`);
    });
    row.addEventListener("dragend", () => {
      drag = null;
      clearMarks();
    });
  }

  function makeRow(depth) {
    const row = document.createElement("li");
    row.className = "bm-row";
    row.tabIndex = 0;
    row.setAttribute("role", "treeitem");
    row.setAttribute("aria-level", String(depth + 1));
    row.style.paddingLeft = `${8 + depth * 12}px`;
    return row;
  }

  function label(text) {
    const span = document.createElement("span");
    span.className = "bm-label";
    span.textContent = text;
    return span;
  }

  function folderRow(folder, depth) {
    const row = makeRow(depth);
    const isOpen = open.has(folder.id);
    row.classList.add("bm-folder");
    row.dataset.folder = String(folder.id);
    row.setAttribute("aria-expanded", String(isOpen));
    row.title = folder.name;
    row.append(svg(CHEVRON, "bm-chevron"), svg(FOLDER, "bm-icon"));
    if (editing?.kind === "folder" && editing.id === folder.id) {
      row.appendChild(
        nameField(folder.name, "Folder name", (name) => host.send("bookmark_folder_rename", { id: folder.id, name })),
      );
    } else {
      row.appendChild(label(folder.name));
      draggable(row, "folder", folder.id);
    }
    row.addEventListener("click", () => toggle(folder.id));
    row.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      folderMenu(folder, ev.clientX, ev.clientY);
    });
    acceptDrops(row, { kind: "folder", item: folder });
    return row;
  }

  function bookmarkRow(bookmark, depth) {
    const row = makeRow(depth);
    row.dataset.bookmark = String(bookmark.id);
    row.title = `${bookmark.title}\n${bookmark.url}`;
    const slot = document.createElement("span");
    slot.className = "bm-icon-slot";
    const favicon = icons.get(hostName(bookmark.url));
    if (favicon) {
      const img = document.createElement("img");
      img.className = "bm-favicon";
      img.alt = "";
      img.src = favicon;
      img.addEventListener("error", () => slot.replaceChildren(host.globe()));
      slot.appendChild(img);
    } else {
      slot.appendChild(host.globe());
    }
    row.appendChild(slot);
    if (editing?.kind === "bookmark" && editing.id === bookmark.id) {
      row.appendChild(
        nameField(bookmark.title, "Bookmark name", (title) => host.send("bookmark_rename", { id: bookmark.id, title })),
      );
    } else {
      row.appendChild(label(bookmark.title));
      draggable(row, "bookmark", bookmark.id);
    }
    const openIt = (background) => host.send("bookmark_open", { id: bookmark.id, background });
    row.addEventListener("click", (ev) => openIt(ev.metaKey));
    row.addEventListener("auxclick", (ev) => {
      if (ev.button === 1) openIt(true);
    });
    row.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      bookmarkMenu(bookmark, ev.clientX, ev.clientY);
    });
    acceptDrops(row, { kind: "bookmark", item: bookmark });
    return row;
  }

  function newFolderRow(parent, depth) {
    const row = makeRow(depth);
    row.append(
      svg(CHEVRON, "bm-chevron"),
      svg(FOLDER, "bm-icon"),
      nameField("", "New folder name", (name) => host.send("bookmark_folder_new", { parent, name })),
    );
    return row;
  }

  function fill(parent, depth) {
    if (editing?.kind === "new" && editing.parent === parent) {
      tree.appendChild(newFolderRow(parent, depth));
    }
    for (const folder of childFolders(parent)) {
      tree.appendChild(folderRow(folder, depth));
      if (open.has(folder.id)) fill(folder.id, depth + 1);
    }
    for (const bookmark of childBookmarks(parent)) {
      tree.appendChild(bookmarkRow(bookmark, depth));
    }
  }

  function render() {
    const nothing = bookmarks.length === 0 && folders.every((f) => f.id === root) && !editing;
    section.hidden = nothing;
    header.setAttribute("aria-expanded", String(expanded));
    tree.hidden = !expanded;
    const scrolled = tree.scrollTop;
    tree.replaceChildren();
    if (expanded) fill(null, 0);
    tree.scrollTop = scrolled;
    host.sectionChanged();
  }

  header.addEventListener("click", () => {
    expanded = !expanded;
    saveView();
    render();
  });
  header.addEventListener("contextmenu", (ev) => {
    ev.preventDefault();
    host.showMenu(
      [
        { label: "New bookmark folder", onClick: () => startEdit({ kind: "new", parent: null }) },
        // U-22: the sidebar has no Bookmarks button; the manager opens from here, the menu (Option+Cmd+B) and the palette.
        { label: "Open Bookmark Manager", onClick: () => host.send("open_panel", { panel: "bookmarks" }) },
      ],
      ev.clientX,
      ev.clientY,
    );
  });
  acceptDrops(header, { kind: "top", item: null });

  tree.addEventListener("keydown", (ev) => {
    const row = ev.target.closest(".bm-row");
    if (!row || ev.target !== row) return;
    const rows = [...tree.querySelectorAll(".bm-row")];
    const at = rows.indexOf(row);
    const folder = row.dataset.folder ? Number(row.dataset.folder) : null;
    if (ev.key === "ArrowDown") rows[at + 1]?.focus();
    else if (ev.key === "ArrowUp") rows[at - 1]?.focus();
    else if (ev.key === "ArrowRight" && folder !== null) toggle(folder, true);
    else if (ev.key === "ArrowLeft" && folder !== null) toggle(folder, false);
    else if (ev.key === "Enter" || ev.key === " ") row.click();
    else return;
    ev.preventDefault();
  });

  window.LetheTree = {
    init(lent) {
      host = lent;
    },
    show(ev) {
      folders = ev.folders || [];
      bookmarks = ev.bookmarks || [];
      root = ev.root;
      expanded = Boolean(ev.expanded);
      open = new Set(ev.open || []);
      // A name being typed is not thrown away by an update from elsewhere.
      if (!editing) render();
    },
    iconFor(url) {
      return icons.get(hostName(url)) || "";
    },
    learnIcons(tabs) {
      let changed = false;
      for (const tab of tabs) {
        const name = tab.favicon && hostName(tab.url);
        if (name && icons.get(name) !== tab.favicon) {
          icons.set(name, tab.favicon);
          changed = true;
        }
      }
      if (changed && expanded && !editing) render();
    },
  };
})();
