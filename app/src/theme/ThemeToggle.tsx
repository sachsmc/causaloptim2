import { useTheme, type ThemeChoice } from './store';

const CHOICES: { value: ThemeChoice; label: string }[] = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
];

export function ThemeToggle() {
  const { choice, setChoice } = useTheme();
  return (
    <label>
      <span className="visually-hidden">Theme</span>
      <select
        className="btn"
        value={choice}
        onChange={(e) => setChoice(e.target.value as ThemeChoice)}
        data-testid="theme-select"
      >
        {CHOICES.map((c) => (
          <option key={c.value} value={c.value}>
            Theme: {c.label}
          </option>
        ))}
      </select>
    </label>
  );
}
