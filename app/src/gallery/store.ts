import { create } from 'zustand';

interface GalleryState {
  open: boolean;
  setOpen(open: boolean): void;
  toggle(): void;
}

/** Visibility of the example-gallery panel (mirrors the explain drawer store). */
export const useGallery = create<GalleryState>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
  toggle: () => set((s) => ({ open: !s.open })),
}));
