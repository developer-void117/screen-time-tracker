import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";

// `npm run dev` in an ordinary browser has no tracker behind it: show sample data instead.
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
  (await import("./demo")).install();
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
