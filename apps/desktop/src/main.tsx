import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { isReal } from "./backend";
import { isWindows } from "./store";
import "./styles.css";

document.documentElement.dataset.platform = isWindows ? "windows" : "mac";

// The app has its own menus. The web view's menu would offer "Reload".
if (isReal) document.addEventListener("contextmenu", (e) => (e.target as Element).matches("input") || e.preventDefault());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
