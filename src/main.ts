import { mount } from "svelte";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App.svelte";
import Popup from "./Popup.svelte";
import Balloon from "./Balloon.svelte";
import Overlay from "./Overlay.svelte";
import Badge from "./Badge.svelte";
import "./app.css";

const target = document.getElementById("app");
if (!target) throw new Error("elemento #app não encontrado");

// O mesmo bundle serve todas as janelas; o rótulo decide o que desenhar.
const label = isTauri() ? getCurrentWindow().label : "main";
document.documentElement.dataset.window = label;

const Component =
  label === "popup"
    ? Popup
    : label === "overlay"
      ? Overlay
      : label === "balloon"
        ? Balloon
        : label === "badge"
          ? Badge
          : App;
export default mount(Component, { target });
