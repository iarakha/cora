// Notices at the bottom right of the window (U-09). They have their own small view above the page,
// so they look the same with the sidebar open, hidden or covering the window. After every change
// the app is told how tall the stack is; at zero it removes the view.
(() => {
  const MAX = 3;
  const TIMED = { success: true, info: true };
  const SHAPES = {
    success: ["M22 11.08V12a10 10 0 1 1-5.93-9.14", "m9 11 3 3L22 4"],
    info: ["M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20Z", "M12 16v-4", "M12 8h.01"],
    warning: ["m21.73 18-8-14a2 2 0 0 0-3.46 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z", "M12 9v4", "M12 17h.01"],
    error: ["M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20Z", "m15 9-6 6", "m9 9 6 6"],
  };
  const stack = document.getElementById("toast-stack");
  let seq = 0;

  function report() {
    const height = Math.ceil(stack.getBoundingClientRect().height);
    window.ipc.postMessage(JSON.stringify({ v: 1, id: ++seq, cmd: "toast_layout", args: { height } }));
  }

  function element(tag, className, text) {
    const node = document.createElement(tag);
    node.className = className;
    if (text) node.textContent = text;
    return node;
  }

  function icon(level) {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    for (const [name, value] of [["viewBox", "0 0 24 24"], ["class", "toast-icon"], ["aria-hidden", "true"]]) {
      svg.setAttribute(name, value);
    }
    for (const d of SHAPES[level]) {
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      path.setAttribute("d", d);
      svg.appendChild(path);
    }
    return svg;
  }

  function dismiss(item) {
    clearTimeout(item.timer);
    item.remove();
    report();
  }

  function show(level, message, detail) {
    const kind = SHAPES[level] ? level : "info";
    // The oldest notice that would leave by itself goes first, so a waiting error stays.
    while (stack.children.length >= MAX) {
      const old = [...stack.children].find((c) => TIMED[c.dataset.level]) || stack.firstElementChild;
      clearTimeout(old.timer);
      old.remove();
    }
    const item = element("li", `toast-item toast-${kind}`);
    item.dataset.level = kind;
    item.setAttribute("role", kind === "error" ? "alert" : "status");
    const body = element("div", "toast-body");
    body.appendChild(element("div", "toast-msg", message));
    if (detail) body.appendChild(element("div", "toast-detail", detail));
    const close = element("button", "icon-btn sm", "×");
    close.type = "button";
    close.setAttribute("aria-label", "Dismiss notification");
    close.addEventListener("click", () => dismiss(item));
    item.append(icon(kind), body, close);
    stack.appendChild(item);
    if (TIMED[kind]) {
      const arm = (ms) => {
        item.timer = setTimeout(() => dismiss(item), ms);
      };
      arm(5000);
      item.addEventListener("mouseenter", () => clearTimeout(item.timer));
      item.addEventListener("mouseleave", () => arm(2000));
    }
    report();
  }

  window.lethe = {
    onEvent(ev) {
      if (ev && ev.type === "toast") show(ev.level, ev.message, ev.detail);
    },
  };
  // The first report says the page is ready for what is waiting.
  report();
})();
