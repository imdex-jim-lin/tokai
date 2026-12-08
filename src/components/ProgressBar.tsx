import { usageTone } from "../lib/usageTone";

type ProgressBarProps = {
  usedPercent: number;
  tone?: "accent" | "semantic" | "muted";
};

function toneFor(usedPercent: number, mode: "accent" | "semantic" | "muted"): string {
  if (mode === "muted") return "transparent";
  if (mode === "accent") return "var(--tokai-fill)";
  return usageTone(usedPercent);
}

export default function ProgressBar(props: ProgressBarProps) {
  // Accessors: a Solid component runs once, so plain values would freeze the bar.
  const clamped = () => Math.max(0, Math.min(100, props.usedPercent));
  const mode = () => props.tone ?? "accent";
  return (
    <div class="progress" role="progressbar" aria-valuenow={clamped()} aria-valuemin={0} aria-valuemax={100}>
      <div
        class="progress__fill"
        style={{
          width: `${clamped()}%`,
          "background-color": toneFor(clamped(), mode()),
        }}
      />
    </div>
  );
}
