import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

const rootElement = document.getElementById("root");
if (rootElement) {
  try {
    ReactDOM.createRoot(rootElement).render(
      <React.StrictMode>
        <App />
      </React.StrictMode>
    );
  } catch (error) {
    rootElement.innerHTML = `<main style="padding:24px;color:#e2e8f0;font:14px system-ui"><h1>UVR Stem</h1><p>No se pudo iniciar la interfaz.</p><pre style="white-space:pre-wrap;color:#fca5a5"></pre></main>`;
    const details = rootElement.querySelector("pre");
    if (details) details.textContent = error instanceof Error ? error.message : String(error);
  }
}
