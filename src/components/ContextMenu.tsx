import { useEffect, useRef } from "react";

export interface ContextMenuItem {
  id: string;
  label: string;
  shortcut?: string;
  danger?: boolean;
  separatorBefore?: boolean;
  onClick: () => void;
}

export interface ContextMenuState {
  x: number;
  y: number;
  items: ContextMenuItem[];
}

interface ContextMenuProps {
  menu: ContextMenuState | null;
  onClose: () => void;
}

export function ContextMenu({ menu, onClose }: ContextMenuProps) {
  const ref = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!menu) return;
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") onClose();
    }
    function handleClick(e: MouseEvent) {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        onClose();
      }
    }
    window.addEventListener("keydown", handleKey);
    window.addEventListener("mousedown", handleClick);
    window.addEventListener("scroll", onClose, true);
    return () => {
      window.removeEventListener("keydown", handleKey);
      window.removeEventListener("mousedown", handleClick);
      window.removeEventListener("scroll", onClose, true);
    };
  }, [menu, onClose]);

  if (!menu || menu.items.length === 0) return null;

  // Clamp menu within viewport bounds
  const menuW = 230;
  const menuH = Math.min(360, menu.items.length * 32 + 16);
  const left = Math.min(menu.x, window.innerWidth - menuW - 8);
  const top = Math.min(menu.y, window.innerHeight - menuH - 8);

  return (
    <div
      ref={ref}
      role="menu"
      style={{ left: Math.max(8, left), top: Math.max(8, top), width: menuW }}
      className="fixed z-[60] rounded-[4px] border border-[var(--border)] bg-[var(--surface)] backdrop-blur-md shadow-[0_18px_50px_rgba(0,0,0,0.55)] py-1.5 text-xs select-none"
    >
      {menu.items.map((item) => (
        <div key={item.id}>
          {item.separatorBefore && (
            <div className="my-1 border-t border-[var(--border)]" />
          )}
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onClose();
              item.onClick();
            }}
            className={`w-full px-3 py-1.5 text-left flex items-center justify-between gap-2 transition-colors ${
              item.danger
                ? "text-[var(--danger)] hover:bg-[var(--danger-soft)]"
                : "text-[var(--ink)] hover:bg-[var(--accent-soft)] hover:text-[var(--accent)]"
            }`}
          >
            <span className="truncate">{item.label}</span>
            {item.shortcut && (
              <kbd className="text-[10px] font-mono text-[var(--faint)] shrink-0">
                {item.shortcut}
              </kbd>
            )}
          </button>
        </div>
      ))}
    </div>
  );
}
