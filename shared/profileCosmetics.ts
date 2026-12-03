// The looks a player can give their profile, like a Steam profile: a theme
// (the accent colours).
// Drawn by shared/profileCosmetics.css, in the app and on openretro.com.br.
//
// The ids are stored by the server (party-server/cloudflare/social/profile.mjs);
// src/services/profileCosmetics.test.ts keeps both lists identical. An id
// these lists do not know reads as the first one.
import type { Language } from "./languages";

type Label = Record<Language, string>;
export interface Cosmetic {
  id: string;
  label: Label;
  /** Two colours for the picker's swatch. */
  swatch: [string, string];
}

export const PROFILE_THEMES: Cosmetic[] = [
  {
    id: "classic",
    label: { "pt-BR": "Clássico", en: "Classic", es: "Clásico" },
    swatch: ["#151833", "#7c5cff"],
  },
  {
    id: "midnight",
    label: { "pt-BR": "Meia-noite", en: "Midnight", es: "Medianoche" },
    swatch: ["#05070d", "#4f8cff"],
  },
  {
    id: "crimson",
    label: { "pt-BR": "Carmesim", en: "Crimson", es: "Carmesí" },
    swatch: ["#1c0a10", "#ff3d5e"],
  },
  {
    id: "forest",
    label: { "pt-BR": "Floresta", en: "Forest", es: "Bosque" },
    swatch: ["#0b1a12", "#3ddc84"],
  },
  {
    id: "ocean",
    label: { "pt-BR": "Oceano", en: "Ocean", es: "Océano" },
    swatch: ["#071a24", "#2ec5e6"],
  },
  {
    id: "sunset",
    label: { "pt-BR": "Pôr do sol", en: "Sunset", es: "Atardecer" },
    swatch: ["#22101a", "#ff9a3d"],
  },
  {
    id: "synthwave",
    label: { "pt-BR": "Synthwave", en: "Synthwave", es: "Synthwave" },
    swatch: ["#160a2a", "#ff4fd8"],
  },
  {
    id: "handheld",
    label: { "pt-BR": "Portátil", en: "Handheld", es: "Portátil" },
    swatch: ["#0f380f", "#9bbc0f"],
  },
  {
    id: "paper",
    label: { "pt-BR": "Papel", en: "Paper", es: "Papel" },
    swatch: ["#f4efe4", "#c2410c"],
  },
];

export interface ProfileLook {
  theme: string;
}
export const DEFAULT_LOOK: ProfileLook = {
  theme: "classic",
};
const known = (list: Cosmetic[], id: string | null | undefined) =>
  list.some((item) => item.id === id) ? id! : list[0].id;
/** The look with every unknown id replaced by its default. */
export function safeLook(
  look: Partial<ProfileLook> | null | undefined,
): ProfileLook {
  return {
    theme: known(PROFILE_THEMES, look?.theme),
  };
}

/** Same rules as the server's chosenUsername. */
export const USERNAME_PATTERN = /^[a-z0-9_]{3,20}$/;
export const BIO_LIMIT = 200;
export const PROFILE_ORIGIN = "https://www.openretro.com.br";
export const profileUrl = (username: string) =>
  `${PROFILE_ORIGIN}/profile/${encodeURIComponent(username)}`;
