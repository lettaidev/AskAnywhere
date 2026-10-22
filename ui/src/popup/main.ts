import { mount } from "svelte";
import "../lib/theme.css";
import PopupApp from "./popup-app.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app mount point");

export default mount(PopupApp, { target });
