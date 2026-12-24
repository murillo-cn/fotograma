import "@fontsource-variable/hanken-grotesk";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";
mount(App, { target: document.getElementById("app") });

// Menu do botão direito e atalhos do navegador embutido (recarregar, imprimir, buscar, voltar, zoom) não fazem parte do app.
if ("__TAURI_INTERNALS__" in window) {
  addEventListener("contextmenu", (e) => e.preventDefault(), true);
  addEventListener("keydown", (e) => {
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (["f3", "f5", "f7"].includes(k) || (mod && ["r", "p", "f", "g", "s", "u", "j", "+", "-", "=", "0"].includes(k)) || (e.altKey && ["arrowleft", "arrowright"].includes(k))) e.preventDefault();
  }, true);
}
