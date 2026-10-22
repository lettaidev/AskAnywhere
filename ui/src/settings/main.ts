import { mount } from "svelte";
import "../lib/theme.css";
import "./settings-form.css";
import SettingsApp from "./settings-app.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app mount point");

export default mount(SettingsApp, { target });
