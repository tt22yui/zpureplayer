import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import App from "./App";
import "./index.css";

const container = document.getElementById("root");

if (container === null) {
  throw new Error("找不到 #root 挂载点，index.html 可能被破坏。");
}

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
