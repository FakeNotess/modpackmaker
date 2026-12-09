import { create } from "zustand";
import { persist } from "zustand/middleware";

export type StudioFinish = "graphite-copper" | "studio-paper" | "forest-ink";

interface UiPreferencesState {
  studioFinish: StudioFinish;
  setStudioFinish: (finish: StudioFinish) => void;
}

export const useUiPreferencesStore = create<UiPreferencesState>()(
  persist(
    (set) => ({
      studioFinish: "graphite-copper",
      setStudioFinish: (studioFinish) => set({ studioFinish }),
    }),
    {
      name: "modpack-studio-ui-prefs",
    }
  )
);
