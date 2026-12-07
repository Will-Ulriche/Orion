import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";

const CONTEXT_MENU_ALLOWED_SELECTOR =
  'input, textarea, [contenteditable]:not([contenteditable="false"]), [data-allow-context-menu]';

window.addEventListener(
  "contextmenu",
  (event) => {
    const target = event.target;
    if (target instanceof Element && target.closest(CONTEXT_MENU_ALLOWED_SELECTOR)) {
      return;
    }
    event.preventDefault();
  },
  { capture: true },
);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
