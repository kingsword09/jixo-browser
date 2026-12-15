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

// Rust supplies only verified module identifiers. The DOM carries no site
// titles, URLs, private-tab details or executable shell commands.
window.updateTasks = ids => {
  const running = new Set(ids);
  for (const task of tasks) {
    const open = running.has(task.dataset.app);
    task.classList.toggle("running", open);
    task.hidden = !open && !task.hasAttribute("data-pinned");
    task.setAttribute("aria-description", open ? "正在运行" : "未运行");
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
