import { mount } from "svelte";
import "../lib/theme.css";
import "../settings/settings-form.css";
import OnboardingApp from "./onboarding-app.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app mount point");

export default mount(OnboardingApp, { target });
