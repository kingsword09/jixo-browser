const saved = sessionStorage.getItem("measurements");
if (!saved && !localStorage.getItem("test")) {
  location.replace("/portable/");
} else {
  await import("./app.js");
  if (saved && window.bundleReport) {
    window.bundleReport.engine = JSON.parse(saved);
    sessionStorage.removeItem("measurements");
  }
}
