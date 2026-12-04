import { create } from 'zustand';

interface ExplainState {
  open: boolean;
  setOpen(open: boolean): void;
  toggle(): void;
}

export const useExplain = create<ExplainState>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
  toggle: () => set((s) => ({ open: !s.open })),
}));
