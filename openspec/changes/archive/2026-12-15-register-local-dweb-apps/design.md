## Reference and design

DnsNMM.kt implements query, search and open. It returns the active instance when one exists. In this frontend host a running instance is a live tab in the application's context at its verified origin. Prefer the original application page, then any page on that origin. Reactivation preserves its document. After the last view closes, open the verified index again. The browser and the application's own context can see a sanitized manifest. A private session has no local application entries. Avoid copying server code, local file paths, permissions and arbitrary manifest links into the directory.

## Verification

Test manifest escaping and routing in Rust. In the release CEF application inspect DNS from the directory page, click its real link, verify view identity, close all application views, reopen through the address bar, verify retained storage, and check a private directory cannot find or open that application.

## Results on Intel macOS 13.7.8

Both the generated archive and @plaoc/cli 0.8.3 output completed the 19-stage CEF flow. The directory fetched query and search results, then a real mouse click restored the existing browser identifier and a JavaScript-only marker without adding a tab. Closing both application views and entering the open link produced a new browser identifier, a fresh document, a working Service Worker and the original local storage. A private session received null, a built-in-only category result and no launch. The 24 Rust tests include markup escaping, built-in ownership and duplicate query rejection.
