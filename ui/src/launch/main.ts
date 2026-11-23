import { mount } from "svelte";
import "../lib/theme.css";
import { setLanguage } from "../lib/i18n";
import { applyTheme } from "../lib/ui-prefs";
import LaunchApp from "./launch-app.svelte";
import { parseLaunchParams } from "./launch-params";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app mount point");

const params = parseLaunchParams(location.hash);
setLanguage(params.language);
applyTheme(params.theme);

export default mount(LaunchApp, { target, props: { hotkey: params.hotkey } });
