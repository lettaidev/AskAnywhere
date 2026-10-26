import type { ModelChoice, ModelPick } from "./ipc";

// The popup's model picker: choices grouped by provider (Settings order), and the
// `<select>` value of a pick ("" = Auto, else the choice's index).

export interface ModelGroup {
  providerId: string;
  name: string;
  items: { index: number; model: string }[];
}

export function groupChoices(choices: ModelChoice[]): ModelGroup[] {
  const groups: ModelGroup[] = [];
  choices.forEach((choice, index) => {
    let group = groups.find((g) => g.providerId === choice.providerId);
    if (!group) {
      group = { providerId: choice.providerId, name: choice.providerName, items: [] };
      groups.push(group);
    }
    group.items.push({ index, model: choice.model });
  });
  return groups;
}

export function pickValue(choices: ModelChoice[], pick: ModelPick): string {
  if (!pick) return "";
  const index = choices.findIndex((c) => c.providerId === pick.providerId && c.model === pick.model);
  return index < 0 ? "" : String(index);
}

export function pickOf(choices: ModelChoice[], value: string): ModelPick {
  const choice = value === "" ? undefined : choices[Number(value)];
  return choice ? { providerId: choice.providerId, model: choice.model } : null;
}
