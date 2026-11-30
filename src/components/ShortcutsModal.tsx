import { Keyboard, X } from "lucide-react";

interface ShortcutsModalProps {
  open: boolean;
  onClose: () => void;
}

const SHORTCUTS: [string, string][] = [
  ["Ctrl + K  /  Ctrl + Shift + P", "Open Command Palette"],
  ["Ctrl + P", "Quick Open File (Go to File in Workspace)"],
  ["Ctrl + Shift + F", "Search across all configs, KubeJS & pack.toml"],
  ["Ctrl + `", "Toggle Integrated Terminal"],
  ["Ctrl + B", "Toggle IDE Sidebar"],
  ["Ctrl + ,", "Open Application Settings"],
  ["Ctrl + /", "Show Keyboard Shortcuts Cheat Sheet"],
  ["Ctrl + S", "Save active file in Code / Config Editor"],
  ["↑ / ↓", "Navigate Command Palette or Terminal history"],
  ["Esc", "Close active modal, drawer, or Command Palette"],
];

export function ShortcutsModal({ open, onClose }: ShortcutsModalProps) {
  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Keyboard Shortcuts"
      onClick={onClose}
      className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-[4px] border border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl overflow-hidden"
      >
        <div className="px-4 py-3 border-b border-[var(--border)] flex items-center justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold text-[var(--ink)]">
            <Keyboard className="w-4 h-4 text-[var(--accent)]" />
            <span>Keyboard Shortcuts</span>
          </div>
          <button
            type="button"
            aria-label="Close shortcuts"
            onClick={onClose}
            className="text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
        <div className="p-4 divide-y divide-[var(--border)] text-xs">
          {SHORTCUTS.map(([keys, desc]) => (
            <div
              key={keys}
              className="py-2.5 flex items-center justify-between gap-4"
            >
              <span className="text-[var(--ink-2)]">{desc}</span>
              <kbd className="px-2 py-0.5 rounded bg-[var(--bg-well)] border border-[var(--border)] font-mono text-[11px] text-[var(--accent)] shrink-0">
                {keys}
              </kbd>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
