import { mount } from "svelte";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App.svelte";
import Popup from "./Popup.svelte";
import "./app.css";

const target = document.getElementById("app");
if (!target) throw new Error("elemento #app não encontrado");

// O mesmo bundle serve as duas janelas; o rótulo decide o que desenhar.
const label = isTauri() ? getCurrentWindow().label : "main";
document.documentElement.dataset.window = label;

export default label === "popup" ? mount(Popup, { target }) : mount(App, { target });
