import { CheckCircle2, AlertCircle, Info, X } from "lucide-react";

export interface ToastItem {
  id: number;
  kind: "success" | "error" | "info";
  message: string;
  actionLabel?: string;
  onAction?: () => void;
}

interface ToastContainerProps {
  toasts: ToastItem[];
  onDismiss: (id: number) => void;
}

export function ToastContainer({ toasts, onDismiss }: ToastContainerProps) {
  if (toasts.length === 0) return null;

  return (
    <div
      aria-live="polite"
      className="fixed bottom-9 right-4 z-50 flex flex-col gap-2 max-w-sm w-full pointer-events-none"
    >
      {toasts.map((t) => (
        <div
          key={t.id}
          className={`pointer-events-auto rounded-[4px] border border-[var(--border-strong)] border-l-2 bg-[var(--surface)] text-[var(--ink)] px-3.5 py-2.5 shadow-[var(--shadow-popover)] flex items-start gap-2.5 text-xs ${
            t.kind === "success"
              ? "border-l-[var(--ok)]"
              : t.kind === "error"
                ? "border-l-[var(--danger)]"
                : "border-l-[var(--accent)]"
          }`}
        >
          {t.kind === "success" ? (
            <CheckCircle2 className="w-4 h-4 text-[var(--ok)] shrink-0 mt-0.5" />
          ) : t.kind === "error" ? (
            <AlertCircle className="w-4 h-4 text-[var(--danger)] shrink-0 mt-0.5" />
          ) : (
            <Info className="w-4 h-4 text-[var(--accent)] shrink-0 mt-0.5" />
          )}
          <div className="flex-1 min-w-0 space-y-1">
            <p className="leading-snug break-words">{t.message}</p>
            {t.actionLabel && t.onAction && (
              <button
                type="button"
                onClick={() => {
                  t.onAction?.();
                  onDismiss(t.id);
                }}
                className="text-[11px] font-semibold underline underline-offset-2 text-[var(--accent)] hover:text-[var(--accent)]"
              >
                {t.actionLabel}
              </button>
            )}
          </div>
          <button
            type="button"
            aria-label="Dismiss notification"
            onClick={() => onDismiss(t.id)}
            className="text-[var(--muted)] hover:text-[var(--ink)] shrink-0"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      ))}
    </div>
  );
}
