"use strict";
const filter = document.querySelector("#filter");
const apps = [...document.querySelectorAll(".grid a")];
const tasks = [...document.querySelectorAll("nav a")];

function updateSearch() {
  const word = filter.value.trim().toLocaleLowerCase();
  for (const app of apps) {
    const text = [app.dataset.app, app.dataset.name, app.textContent].join(" ");
    app.hidden = !text.toLocaleLowerCase().includes(word);
  }
  document.querySelector("#empty").hidden = apps.some(app => !app.hidden);
}
filter.addEventListener("input", updateSearch);
document.addEventListener("keydown", event => {
  if (event.metaKey && event.key.toLowerCase() === "k") {
    event.preventDefault();
    filter.select();
  } else if (event.key === "Escape") {
    filter.value = "";
    updateSearch();
    filter.blur();
  }
});

const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const moving = new Map();
function stopMotion() {
  for (const animation of moving.values()) animation.cancel();
  moving.clear();
}
reduced.addEventListener("change", stopMotion);
document.addEventListener("visibilitychange", stopMotion);

function move(item, frames, duration) {
  const animation = item.animate(frames, {
    duration, easing: "cubic-bezier(.22,.82,.26,1)", composite: "replace"
  });
  moving.set(item, animation);
  animation.onfinish = () => {
    if (moving.get(item) === animation) moving.delete(item);
  };
}

// Rust supplies only verified module identifiers. The DOM carries no site
// titles, URLs, private-tab details or executable shell commands.
window.updateTasks = ids => {
  const running = new Set(ids);
  const willHide = task => !running.has(task.dataset.app) && !task.hasAttribute("data-pinned");
  const reflow = tasks.some(task => task.hidden !== willHide(task));
  const animate = reflow && !reduced.matches && !document.hidden;
  // Read all current presentation positions before mutating layout. If an
  // interrupt arrives, take the next step from the icon's on-screen position.
  const before = new Map();
  if (animate) {
    for (const task of tasks) {
      if (!task.hidden) before.set(task, task.getBoundingClientRect().left);
    }
  }
  if (reflow) stopMotion();
  for (const task of tasks) {
    const open = running.has(task.dataset.app);
    task.classList.toggle("running", open);
    task.hidden = willHide(task);
    task.setAttribute("aria-description", open ? "正在运行" : "未运行");
  }
  if (!animate) return;
  const after = tasks.filter(task => !task.hidden).map(task =>
    [task, task.getBoundingClientRect().left]);
  for (const [task, left] of after) {
    if (!before.has(task)) {
      move(task, [
        {opacity: 0, transform: "translateY(7px) scale(.82)"},
        {opacity: 1, transform: "translateY(-1px) scale(1.035)", offset: .68},
        {opacity: 1, transform: "none"}
      ], 240);
    } else {
      const distance = before.get(task) - left;
      if (Math.abs(distance) > .5) {
        move(task, [{transform: "translateX(" + distance + "px)"}, {transform: "none"}], 210);
      }
    }
  }
};
function clock() {
  const now = new Date();
  document.querySelector("#date").textContent = now.toLocaleDateString("zh-CN",
    {month: "short", day: "numeric", weekday: "short"});
  document.querySelector("#time").textContent = now.toLocaleTimeString("zh-CN",
    {hour: "2-digit", minute: "2-digit", hour12: false});
  setTimeout(clock, 60100 - now.getSeconds() * 1000 - now.getMilliseconds());
}
clock();
