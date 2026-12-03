// The 15 preset account icons, by the number the server stores (0 to 14),
// with the gradient each is drawn on. The app names them in
// src/features/social/accountAvatars.tsx; the website draws public profiles.
import {
  Bot,
  Cat,
  Crown,
  Flame,
  Gamepad2,
  Gem,
  Ghost,
  Heart,
  Joystick,
  Rocket,
  Shield,
  Skull,
  Star,
  Swords,
  Zap,
  type LucideIcon,
} from "lucide-react";

export const AVATAR_ART: { icon: LucideIcon; from: string; to: string }[] = [
  { icon: Gamepad2, from: "#7c5cff", to: "#3d7bff" },
  { icon: Joystick, from: "#ff5c8a", to: "#c2338f" },
  { icon: Ghost, from: "#5ee7df", to: "#3a8dde" },
  { icon: Rocket, from: "#ff9a3d", to: "#ff4f4f" },
  { icon: Star, from: "#ffd84d", to: "#ff9f1c" },
  { icon: Heart, from: "#ff6b9a", to: "#e0245e" },
  { icon: Crown, from: "#f6c453", to: "#b7791f" },
  { icon: Zap, from: "#b4f04a", to: "#2fb36b" },
  { icon: Flame, from: "#ff7a3d", to: "#d1311f" },
  { icon: Skull, from: "#8d93a5", to: "#3e4352" },
  { icon: Swords, from: "#6aa6ff", to: "#4552d6" },
  { icon: Shield, from: "#43d19e", to: "#16806a" },
  { icon: Cat, from: "#ffb36b", to: "#d9744a" },
  { icon: Bot, from: "#9aa8ff", to: "#5a46c7" },
  { icon: Gem, from: "#7df3ff", to: "#a45cff" },
];
/** The art for a stored number; anything out of range draws the first. */
export const avatarArt = (avatar: number | null | undefined) =>
  AVATAR_ART[
    Number.isInteger(avatar) && avatar! >= 0 && avatar! < AVATAR_ART.length
      ? avatar!
      : 0
  ];
