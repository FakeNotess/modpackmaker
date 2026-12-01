import { create } from "zustand";
import { persist } from "zustand/middleware";

export type UiMode = "easy" | "ide";
export type StudioFinish = "graphite-copper" | "studio-paper" | "forest-ink";

export interface PanelSizes {
  sidebar: number;
  bottomDrawer: number;
  contextualDrawer: number;
}

interface UiPreferencesState {
  uiMode: UiMode;
  ideContextualDrawer: boolean;
  studioFinish: StudioFinish;
  panelSizes: PanelSizes;
  setUiMode: (mode: UiMode) => void;
  toggleUiMode: () => void;
  setIdeContextualDrawer: (enabled: boolean) => void;
  setStudioFinish: (finish: StudioFinish) => void;
  setPanelSize: (key: keyof PanelSizes, size: number) => void;
}

export const useUiPreferencesStore = create<UiPreferencesState>()(
  persist(
    (set) => ({
      uiMode: "easy",
      ideContextualDrawer: true,
      studioFinish: "graphite-copper",
      panelSizes: {
        sidebar: 260,
        bottomDrawer: 220,
        contextualDrawer: 320,
      },
      setUiMode: (uiMode) => set({ uiMode }),
      toggleUiMode: () =>
        set((s) => ({ uiMode: s.uiMode === "easy" ? "ide" : "easy" })),
      setIdeContextualDrawer: (ideContextualDrawer) =>
        set({ ideContextualDrawer }),
      setStudioFinish: (studioFinish) => set({ studioFinish }),
      setPanelSize: (key, size) =>
        set((s) => ({
          panelSizes: { ...s.panelSizes, [key]: size },
        })),
    }),
    {
      name: "modpack-studio-ui-prefs",
    }
  )
);
