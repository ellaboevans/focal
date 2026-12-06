// Sileo's toasts for the landing page, which is plain HTML. This bundles
// React and Sileo into site/js/toast.js (and its styles into toast.css),
// loaded by the page the first time a toast is needed. Rebuild with
// `npm ci && npm run build` in this folder.
import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { Toaster, sileo } from "sileo";
import "sileo/styles.css";

const host = document.createElement("div");
host.id = "toasts";
document.body.append(host);
// Sileo draws a toast's button as <a href="#">: stop that "#" from jumping
// the page to the top after the button's own action has run.
host.addEventListener("click", (e) => {
  if (e.target.closest("a[data-sileo-button]")) e.preventDefault();
});
// Sileo names themes for the page behind the toast: "light" draws the dark
// toast (#1a1a1a with light text) that suits this dark page.
createRoot(host).render(createElement(Toaster, { position: "top-center", theme: "light", offset: { top: 76 } }));

export { sileo };
