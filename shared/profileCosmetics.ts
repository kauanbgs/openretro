// The looks a player can give their profile, like a Steam profile: a theme
// (the page's colours), a banner (the art behind the name) and an avatar frame.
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

export const PROFILE_BANNERS: Cosmetic[] = [
  {
    id: "cover",
    label: {
      "pt-BR": "Jogo mais jogado",
      en: "Most played game",
      es: "Juego más jugado",
    },
    swatch: ["#2a2f4a", "#59607d"],
  },
  {
    id: "dusk",
    label: { "pt-BR": "Crepúsculo", en: "Dusk", es: "Crepúsculo" },
    swatch: ["#ff7e5f", "#6a3093"],
  },
  {
    id: "grid",
    label: { "pt-BR": "Grade neon", en: "Neon grid", es: "Rejilla neón" },
    swatch: ["#1a0b3d", "#ff4fd8"],
  },
  {
    id: "stars",
    label: { "pt-BR": "Estrelas", en: "Stars", es: "Estrellas" },
    swatch: ["#060818", "#c9d6ff"],
  },
  {
    id: "aurora",
    label: { "pt-BR": "Aurora", en: "Aurora", es: "Aurora" },
    swatch: ["#0b3d3a", "#7f5cff"],
  },
  {
    id: "pixels",
    label: { "pt-BR": "Pixels", en: "Pixels", es: "Píxeles" },
    swatch: ["#3d7bff", "#ffd84d"],
  },
  {
    id: "lava",
    label: { "pt-BR": "Lava", en: "Lava", es: "Lava" },
    swatch: ["#3b0a0a", "#ff6a00"],
  },
  {
    id: "circuit",
    label: { "pt-BR": "Circuito", en: "Circuit", es: "Circuito" },
    swatch: ["#04140f", "#29e59b"],
  },
  {
    id: "waves",
    label: { "pt-BR": "Ondas", en: "Waves", es: "Olas" },
    swatch: ["#0a2a4a", "#5ee7df"],
  },
];

export const PROFILE_FRAMES: Cosmetic[] = [
  {
    id: "none",
    label: { "pt-BR": "Sem moldura", en: "No frame", es: "Sin marco" },
    swatch: ["#3a3f55", "#3a3f55"],
  },
  {
    id: "gold",
    label: { "pt-BR": "Ouro", en: "Gold", es: "Oro" },
    swatch: ["#f6d365", "#b7791f"],
  },
  {
    id: "neon",
    label: { "pt-BR": "Neon", en: "Neon", es: "Neón" },
    swatch: ["#00f0ff", "#ff00e5"],
  },
  {
    id: "pixel",
    label: { "pt-BR": "Pixel", en: "Pixel", es: "Píxel" },
    swatch: ["#ffffff", "#1f1f1f"],
  },
  {
    id: "rainbow",
    label: { "pt-BR": "Arco-íris", en: "Rainbow", es: "Arcoíris" },
    swatch: ["#ff4f4f", "#4f8cff"],
  },
  {
    id: "flame",
    label: { "pt-BR": "Chamas", en: "Flames", es: "Llamas" },
    swatch: ["#ffd23f", "#ff3d00"],
  },
  {
    id: "ice",
    label: { "pt-BR": "Gelo", en: "Ice", es: "Hielo" },
    swatch: ["#e0f7ff", "#5ab9ea"],
  },
  {
    id: "cartridge",
    label: { "pt-BR": "Cartucho", en: "Cartridge", es: "Cartucho" },
    swatch: ["#8d93a5", "#3e4352"],
  },
];

export interface ProfileLook {
  theme: string;
  banner: string;
  frame: string;
}
export const DEFAULT_LOOK: ProfileLook = {
  theme: "classic",
  banner: "cover",
  frame: "none",
};
const known = (list: Cosmetic[], id: string | null | undefined) =>
  list.some((item) => item.id === id) ? id! : list[0].id;
/** The look with every unknown id replaced by its default. */
export function safeLook(
  look: Partial<ProfileLook> | null | undefined,
): ProfileLook {
  return {
    theme: known(PROFILE_THEMES, look?.theme),
    banner: known(PROFILE_BANNERS, look?.banner),
    frame: known(PROFILE_FRAMES, look?.frame),
  };
}

/** Same rules as the server's chosenUsername. */
export const USERNAME_PATTERN = /^[a-z0-9_]{3,20}$/;
export const BIO_LIMIT = 200;
export const PROFILE_ORIGIN = "https://www.openretro.com.br";
export const profileUrl = (username: string) =>
  `${PROFILE_ORIGIN}/profile/${encodeURIComponent(username)}`;
