import React from "react";
import ReactDOM from "react-dom/client";
import { api } from "./api";
import App from "./App";

// `npm run dev` in an ordinary browser has no tracker behind it: show sample data instead.
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
  (await import("./demo")).install();
}

// Before the first drawing, so the window never flashes in another colour.
try {
  document.documentElement.dataset.accent = (await api.settings()).accent;
} catch {
  // The default colour will do; the pages show what is wrong.
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
