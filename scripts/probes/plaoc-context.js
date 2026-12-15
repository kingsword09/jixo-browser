// Included only in the three packaged top-level test documents.
window.plaocProbe = (name, report) => {
  const pages = {functional: "/legacy.html", legacy: "/gpu.html", gpu: "/"};
  const measurements = JSON.parse(sessionStorage.getItem("measurements") || "{}");
  measurements[name] = {origin: location.origin, path: location.pathname,
    topLevel: window === window.top, secure: isSecureContext, visibility: document.visibilityState, report};
  sessionStorage.setItem("measurements", JSON.stringify(measurements));
  requestAnimationFrame(() => requestAnimationFrame(() => location.replace(pages[name])));
};
