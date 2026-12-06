import { For } from "solid-js";
import { themes } from "../../lib/theme";

type ThemePickerProps = {
  value: string;
  onChange: (themeId: string) => void;
};

export default function ThemePicker(props: ThemePickerProps) {
  return (
    <label class="theme-picker">
      <span class="theme-picker__label">Theme</span>
      <select
        class="theme-picker__select"
        value={props.value}
        onChange={(e) => props.onChange(e.currentTarget.value)}
      >
        <For each={themes}>{(theme) => <option value={theme.id}>{theme.name}</option>}</For>
      </select>
    </label>
  );
}
